<script>
  import { onMount, tick } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { worldDate, remaining } from './worldDisplay.js';
  import {
    ARBITRATION_DAYS as DAYS, ARBITRATION_HOUR as HOUR, arbitrationSearch, filterArbitrations,
    readArbitrationPreferences, removeArbitrationPreset, saveArbitrationPreset, toggleArbitrationNode,
  } from './arbitrationFilters.js';
  import {
    arbitrationSlotKey, MAX_ARBITRATION_EXPORT_SLOTS, renderArbitrationPng, selectedArbitrationSlots,
  } from './arbitrationExport.js';

  let { now } = $props();
  const PAGE_SIZE = 70;
  const LEGACY_PRESETS = 'wfhelper-rust:arbitration-filters';
  const PREFERENCES = 'wfhelper-rust:arbitrations-v2';
  const number = new Intl.NumberFormat('fr-FR');
  const day = new Intl.DateTimeFormat('fr-FR', { weekday: 'long', month: 'short', day: 'numeric' });
  const time = new Intl.DateTimeFormat('fr-FR', { hour: '2-digit', minute: '2-digit' });
  const collator = new Intl.Collator('fr-FR');
  let data = $state.raw(null);
  let warning = $state('');
  let busy = $state(false);
  let days = $state(7);
  let query = $state('');
  let mission = $state('');
  let faction = $state('');
  let selectedNodes = $state.raw(null);
  let favorites = $state.raw([]);
  let favoritesOnly = $state(false);
  let nodeQuery = $state('');
  let page = $state(0);
  let presets = $state([]);
  let presetName = $state('');
  let selected = $state('');
  let presetStatus = $state('');
  let exportSelection = $state.raw(new Set());
  let exportBusy = $state(false);
  let exportStatus = $state('');
  let reminders = $state.raw(null);
  let remindersBusy = $state(false);
  let remindersMessage = $state('');
  let noticeMinutes = $state(10);
  let table = $state(null);
  const catalog = $derived(data?.rows ?? []);
  const options = (key) => [...new Set(catalog.map(row => row[key]).filter(Boolean))].sort(collator.compare);
  const missions = $derived(options('mission'));
  const factions = $derived(options('faction'));
  const nodes = $derived([...new Map(catalog.map(row => [row.nodeId, row.node]))].sort((a, b) => collator.compare(a[1], b[1])));
  const search = $derived(arbitrationSearch(catalog, query));
  const nodeSearch = $derived(arbitrationSearch(catalog, nodeQuery));
  const shownNodes = $derived(nodes.filter(([id]) => (search.nodes === null || search.nodes.has(id))
    && (nodeSearch.nodes === null || nodeSearch.nodes.has(id))));
  const nodeSelection = $derived(selectedNodes === null ? null : new Set(selectedNodes));
  const starred = $derived(new Set(favorites));
  const filters = $derived({ query, mission, faction, nodes: selectedNodes, days, favoritesOnly });
  const rows = $derived(filterArbitrations(catalog, filters, favorites, now, search));
  const exportRows = $derived(selectedArbitrationSlots(rows, exportSelection));
  const pages = $derived(Math.ceil(rows.length / PAGE_SIZE));
  const currentPage = $derived(Math.min(page, Math.max(0, pages - 1)));
  const paged = $derived(rows.slice(currentPage * PAGE_SIZE, (currentPage + 1) * PAGE_SIZE));
  const noticeRows = $derived(new Map((reminders?.rows ?? []).map(row => [row.key, row])));

  async function loadReminders(changes = {}) {
    if (remindersBusy) return;
    remindersBusy = true;
    try {
      const previousLead = reminders?.leadMinutes;
      const incoming = await invoke('arbitration_reminders', changes);
      if (previousLead == null || noticeMinutes === previousLead || changes.leadMinutes != null) {
        noticeMinutes = incoming.leadMinutes;
      }
      reminders = incoming;
      if (incoming.favoriteEnabled) favorites = incoming.favoriteNodes;
      if (changes.key != null) remindersMessage = changes.enabled ? 'Rappel enregistré.' : 'Rappel retiré.';
      else if (changes.leadMinutes != null) remindersMessage = 'Délai enregistré.';
      else if (changes.favoriteEnabled != null) remindersMessage = changes.favoriteEnabled ? 'Rappels des favoris activés.' : 'Rappels des favoris désactivés.';
      else if (changes.favoriteNode != null) remindersMessage = 'Favoris mis à jour.';
      else if (changes.systemEnabled != null) remindersMessage = changes.systemEnabled
        ? 'Notifications système réactivées.' : 'Notifications système suspendues.';
      if (changes.favoriteNode != null) changeFilters();
    } catch (reason) { remindersMessage = String(reason); }
    finally { remindersBusy = false; }
  }

  function changeNotice(row) {
    const key = arbitrationSlotKey(row);
    loadReminders({ key, enabled: !noticeRows.has(key) });
  }

  async function refresh() {
    if (busy) return;
    busy = true;
    warning = '';
    try {
      const incoming = await invoke('arbitration_schedule');
      exportSelection = new Set(selectedArbitrationSlots(incoming.rows, exportSelection).map(arbitrationSlotKey));
      data = incoming;
      warning = incoming.warning ?? '';
      goTo(0);
    } catch (reason) { warning = String(reason); }
    finally { busy = false; }
  }

  function goTo(next) {
    page = next;
    if (table) table.scrollTop = 0;
  }

  function persist() {
    try { localStorage.setItem(PREFERENCES, JSON.stringify({ filters, favorites, presets })); }
    catch { presetStatus = 'Choix conservés pour cette session.'; }
  }

  async function changeFilters() {
    goTo(0);
    await tick();
    persist();
  }

  function setNodes(selection) {
    selectedNodes = selection;
    changeFilters();
  }

  function toggleFavorite(id) {
    if (reminders?.favoriteEnabled) {
      loadReminders({ favoriteNode: id });
      return;
    }
    favorites = toggleArbitrationNode(favorites, id, []);
    changeFilters();
  }

  function save() {
    const name = presetName.trim();
    if (!name) return;
    presets = saveArbitrationPreset(presets, name, filters);
    selected = name;
    presetName = '';
    presetStatus = 'Préréglage enregistré.';
    persist();
  }

  function setFilters(preset) {
    ({ query, mission, faction, days, favoritesOnly } = preset);
    selectedNodes = preset.nodes;
  }

  function apply() {
    const preset = presets.find(item => item.name === selected);
    if (!preset) return;
    setFilters(preset);
    presetStatus = 'Préréglage appliqué.';
    changeFilters();
  }

  function removePreset() {
    presets = removeArbitrationPreset(presets, selected);
    selected = '';
    presetStatus = 'Préréglage supprimé.';
    persist();
  }

  function toggleExport(row) {
    const key = arbitrationSlotKey(row);
    const selection = new Set(exportSelection);
    if (selection.has(key)) selection.delete(key);
    else selection.add(key);
    exportSelection = selection;
    exportStatus = '';
  }

  async function shareImage(download = false) {
    if (exportBusy || !exportRows.length) return;
    if (exportRows.length > MAX_ARBITRATION_EXPORT_SLOTS) {
      exportStatus = 'Choisis au plus ' + MAX_ARBITRATION_EXPORT_SLOTS + ' créneaux visibles par image.';
      return;
    }
    exportBusy = true;
    exportStatus = '';
    try {
      if (download) {
        const url = URL.createObjectURL(await renderArbitrationPng(exportRows));
        const link = document.createElement('a');
        link.href = url;
        link.download = 'wfhelper-arbitrages.png';
        link.click();
        setTimeout(() => URL.revokeObjectURL(url), 1000);
        exportStatus = 'Téléchargement de l’image demandé.';
      } else {
        if (!navigator.clipboard?.write || !globalThis.ClipboardItem
          || ClipboardItem.supports?.('image/png') === false) {
          throw new Error('Copie PNG indisponible.');
        }
        // Start the write within the click, passing the encoder promise to keep
        // clipboard user activation even on strict webviews.
        const image = renderArbitrationPng(exportRows);
        await navigator.clipboard.write([new ClipboardItem({ 'image/png': image })]);
        exportStatus = 'Image copiée dans le presse-papiers.';
      }
    } catch {
      exportStatus = download ? 'Impossible d’enregistrer l’image.' : 'Copie indisponible. Utilise « Enregistrer le PNG ».';
    } finally { exportBusy = false; }
  }

  function read(key) {
    try {
      const raw = localStorage.getItem(key);
      return raw && raw.length < 512 * 1024 ? JSON.parse(raw) : null;
    } catch { return null; }
  }

  onMount(() => {
    const saved = readArbitrationPreferences(read(PREFERENCES), read(LEGACY_PRESETS));
    setFilters(saved.filters);
    favorites = saved.favorites;
    presets = saved.presets;
    refresh();
    loadReminders();
    const statusTimer = setInterval(() => loadReminders(), 15_000);
    return () => clearInterval(statusTimer);
  });
</script>

<section aria-labelledby="arbitration-title">
  <header>
    <div><h2 id="arbitration-title">Arbitrages</h2><p>{data ? 'browse.wf · ' + worldDate.format(data.source) : 'Calendrier browse.wf'}</p></div>
    <button type="button" disabled={busy} onclick={refresh}>Actualiser le calendrier</button>
  </header>
  {#if warning}<p class="notice" role="status">{warning}</p>{/if}
  {#if busy && !data}<p role="status">Chargement du calendrier…</p>{/if}
  {#if data}
    <search class="arbitration-filters" aria-label="Filtrer les arbitrages">
      <label for="arbi-query">Recherche<input id="arbi-query" type="search" maxlength="160" bind:value={query} oninput={() => goTo(0)} onchange={persist}></label>
      <label for="arbi-days">Période<select id="arbi-days" bind:value={days} onchange={changeFilters}>
        {#each DAYS as length}<option value={length}>{length} jours</option>{/each}
      </select></label>
      <label for="arbi-mission">Mission<select id="arbi-mission" bind:value={mission} onchange={changeFilters}>
        <option value="">Toutes</option>
        {#each missions as value}<option value={value}>{value}</option>{/each}
      </select></label>
      <label for="arbi-faction">Faction<select id="arbi-faction" bind:value={faction} onchange={changeFilters}>
        <option value="">Toutes</option>
        {#each factions as value}<option value={value}>{value}</option>{/each}
      </select></label>
      <label class="inline"><input type="checkbox" bind:checked={favoritesOnly} onchange={changeFilters}> Favoris seulement</label>
    </search>
    <details class="node-filters">
      <summary>Nœuds · {nodeSelection === null ? 'Tous' : number.format(nodes.filter(([id]) => nodeSelection.has(id)).length) + ' sélectionnés'}</summary>
      <div class="arbitration-filters">
        <label for="arbi-node">Rechercher un nœud<input id="arbi-node" type="search" bind:value={nodeQuery}></label>
        <button type="button" onclick={() => setNodes(null)}>Tous les nœuds</button>
        <button type="button" onclick={() => setNodes([])}>Aucun nœud</button>
      </div>
      <ul class="node-list">
        {#each shownNodes as [id, label] (id)}
          <li>
            <label class="inline"><input type="checkbox" checked={nodeSelection === null || nodeSelection.has(id)}
              onchange={() => setNodes(toggleArbitrationNode(selectedNodes, id, nodes.map(([node]) => node)))}>{label}</label>
            <button type="button" class="favorite" aria-label={'Favori · ' + label} aria-pressed={starred.has(id)}
              disabled={reminders?.favoriteEnabled && remindersBusy}
              onclick={() => toggleFavorite(id)}>{starred.has(id) ? '★' : '☆'}</button>
          </li>
        {:else}
          <li>Aucun nœud pour cette recherche.</li>
        {/each}
      </ul>
    </details>
    <details>
      <summary>Préréglages</summary>
      <div class="arbitration-presets">
        <label for="arbi-save">Nom du préréglage<input id="arbi-save" maxlength="60" bind:value={presetName}></label>
        <button type="button" onclick={save} disabled={!presetName.trim()}>Enregistrer les filtres</button>
        {#if presets.length}
          <label for="arbi-presets">Préréglage<select id="arbi-presets" bind:value={selected}>
            <option value="">Sélectionner</option>
            {#each presets as preset (preset.name)}<option value={preset.name}>{preset.name}</option>{/each}
          </select></label>
          <button type="button" onclick={apply} disabled={!selected}>Appliquer</button>
          <button type="button" onclick={removePreset} disabled={!selected}>Supprimer</button>
        {/if}
      </div>
      {#if presetStatus}<p role="status">{presetStatus}</p>{/if}
    </details>
    <p id="arbitration-results" role="status">{number.format(rows.length)} créneau{rows.length === 1 ? '' : 'x'}{#if search.unknown.length} · Termes non reconnus : {search.unknown.join(', ')}{/if}</p>
    <details class="node-filters">
      <summary>Rappels système</summary>
      <p>Les rappels sont envoyés avant le créneau pendant que WFHelper Rust est ouvert, y compris depuis un autre onglet.</p>
      <label><input type="checkbox" checked={reminders?.systemEnabled !== false} disabled={!reminders || remindersBusy}
        onchange={(event) => loadReminders({ systemEnabled: event.currentTarget.checked })}>
        Activer les notifications système des Arbitrages</label>
      {#if reminders?.systemEnabled === false}<p>Les rappels programmés restent enregistrés pendant la suspension.</p>{/if}
      <button type="button" aria-pressed={reminders?.favoriteEnabled === true}
        disabled={!reminders || remindersBusy}
        onclick={() => loadReminders(reminders.favoriteEnabled
          ? { favoriteEnabled: false }
          : { favoriteEnabled: true, favoriteNodes: favorites })}>
        Rappels des nœuds favoris
      </button>
      {#if reminders?.favoriteEnabled}
        <p>{favorites.length ? number.format(favorites.length) + ' nœud(s) suivi(s).' : 'Ajoute un favori dans « Nœuds » pour recevoir ses rappels.'}</p>
      {/if}
      <form class="arbitration-filters" onsubmit={(event) => {
        event.preventDefault();
        loadReminders({ leadMinutes: noticeMinutes });
      }}>
        <label for="arbi-reminder-lead">Minutes avant le début<input id="arbi-reminder-lead" type="number" min="1" max="120" required bind:value={noticeMinutes}></label>
        <button type="submit" disabled={!reminders || remindersBusy}>Enregistrer le délai</button>
      </form>
    </details>
    {#if remindersMessage}<p role="status">{remindersMessage}</p>{/if}
    <div class="arbitration-export" aria-label="Partager les créneaux">
      <button type="button" disabled={!exportRows.length || exportBusy} onclick={() => shareImage()}>
        Copier l’image ({exportRows.length})
      </button>
      <button type="button" disabled={!exportRows.length || exportBusy} onclick={() => shareImage(true)}>Enregistrer le PNG</button>
      <button type="button" disabled={!exportSelection.size} onclick={() => { exportSelection = new Set(); exportStatus = ''; }}>Effacer la sélection</button>
      <span role="status">{exportStatus}</span>
    </div>
    {#if paged.length}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex (Scrollable results need a keyboard focus target.) -->
      <div class="inventory-table arbitration-table" bind:this={table} tabindex="0" role="region" aria-labelledby="arbitration-results">
        <table>
          <thead><tr><th scope="col">Nœud</th><th scope="col">Mission</th><th scope="col">Faction</th><th scope="col">Heure locale</th><th scope="col">Créneau</th><th scope="col">Rappel</th><th scope="col">Image</th></tr></thead>
          <tbody>
            {#each paged as row (arbitrationSlotKey(row))}
              {@const reminder = noticeRows.get(arbitrationSlotKey(row))}
              <tr><th scope="row">{row.node}</th><td>{row.mission ?? '—'}</td><td>{row.faction ?? '—'}</td>
                <td>{day.format(row.epochMs)} · {time.format(row.epochMs)}</td>
                <td>{row.epochMs <= now ? 'En cours · ' + remaining(row.epochMs + HOUR, now) : 'Dans ' + remaining(row.epochMs, now)}</td>
                <td>{#if reminder?.sent}Traité
                  {:else if row.epochMs > now}
                    <button type="button" disabled={!reminders || remindersBusy} aria-pressed={Boolean(reminder)}
                      aria-label={'Rappel · ' + row.node + ' · ' + day.format(row.epochMs) + ' · ' + time.format(row.epochMs)}
                      onclick={() => changeNotice(row)}>{reminder ? 'Activé' : 'Activer'}</button>
                  {:else}—{/if}</td>
                <td><input type="checkbox" checked={exportSelection.has(arbitrationSlotKey(row))}
                  aria-label={'Inclure ' + row.node + ' · ' + day.format(row.epochMs) + ' · ' + time.format(row.epochMs)}
                  onchange={() => toggleExport(row)}></td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
      {#if pages > 1}
        <div class="inventory-pages" aria-label="Pages du calendrier">
          <button disabled={currentPage === 0} onclick={() => goTo(currentPage - 1)}>Précédente</button>
          <span>{currentPage + 1} / {pages}</span>
          <button disabled={currentPage + 1 === pages} onclick={() => goTo(currentPage + 1)}>Suivante</button>
        </div>
      {/if}
    {:else}<p>Aucun créneau ne correspond à ces filtres.</p>{/if}
  {/if}
</section>

<style>
  .arbitration-filters, .arbitration-presets {
    display: flex; flex-wrap: wrap; align-items: end; gap: .55rem;
    margin-block: .8rem;
  }
  .arbitration-export { display: flex; align-items: center; flex-wrap: wrap; gap: .55rem; margin-block: .8rem; }
  label { display: grid; gap: .25rem; min-inline-size: 0; color: var(--muted); }
  select, input { max-inline-size: 100%; }
  summary { cursor: pointer; }
  .inline { display: flex; align-items: center; gap: .45rem; }
  .node-filters { margin-block: .8rem; }
  .node-list { max-block-size: 15rem; overflow: auto; margin: .55rem 0; padding: 0; list-style: none; }
  .node-list li { display: flex; justify-content: space-between; align-items: center; gap: .6rem; padding: .2rem .5rem; border-block-end: 1px solid var(--border); }
  .favorite { min-inline-size: 2rem; }
  .favorite[aria-pressed='true'] { color: var(--accent); }
  .arbitration-table { max-block-size: 55vh; }
  .arbitration-table table { min-inline-size: 34rem; }
  tbody th { position: sticky; inset-inline-start: 0; background: var(--panel); }
</style>
