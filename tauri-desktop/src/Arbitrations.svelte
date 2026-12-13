<script>
  import { onMount, tick } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { worldDate, secondsRemaining } from './worldDisplay.js';
  import {
    ARBITRATION_DAYS as DAYS, ARBITRATION_DEFAULT_DAYS, ARBITRATION_HOUR as HOUR, arbitrationSearch, filterArbitrations,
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
  let days = $state(ARBITRATION_DEFAULT_DAYS);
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
  let confirmation = $state();
  let pendingAction = $state('');
  let exportSelection = $state.raw(new Set());
  let exportBusy = $state(false);
  let exportStatus = $state('');
  let reminders = $state.raw(null);
  let remindersBusy = $state(false);
  let remindersMessage = $state('');
  let noticeMinutes = $state(5);
  let table = $state(null);
  const catalog = $derived(data?.rows ?? []);
  const options = (key) => [...new Set(catalog.map(row => row[key]).filter(Boolean))].sort(collator.compare);
  const missions = $derived(options('mission'));
  const factions = $derived(options('faction'));
  const nodes = $derived([...new Map(catalog.map(row => [row.nodeId, row]))].sort((a, b) => collator.compare(a[1].node, b[1].node)));
  const search = $derived(arbitrationSearch(catalog, query));
  const nodeSearch = $derived(arbitrationSearch(catalog, nodeQuery));
  const shownNodes = $derived(nodes.filter(([id]) => (search.nodes === null || search.nodes.has(id))
    && (nodeSearch.nodes === null || nodeSearch.nodes.has(id)))
    .sort(([first], [second]) => Number(Boolean(nodeSelection?.has(second))) - Number(Boolean(nodeSelection?.has(first)))));
  const nodeSelection = $derived(selectedNodes === null ? null : new Set(selectedNodes));
  const starred = $derived(new Set(favorites));
  const filters = $derived({ query, mission, faction, nodes: selectedNodes, days, favoritesOnly });
  const rows = $derived(filterArbitrations(catalog, filters, favorites, now, search));
  const exportRows = $derived(selectedArbitrationSlots(rows, exportSelection));
  const pages = $derived(Math.ceil(rows.length / PAGE_SIZE));
  const currentPage = $derived(Math.min(page, Math.max(0, pages - 1)));
  const paged = $derived(rows.slice(currentPage * PAGE_SIZE, (currentPage + 1) * PAGE_SIZE));
  const dayGroups = $derived.by(() => {
    const groups = new Map();
    for (const row of paged) {
      const label = day.format(row.epochMs);
      if (!groups.has(label)) groups.set(label, []);
      groups.get(label).push(row);
    }
    return groups;
  });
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

  function changeLeadTime(input) {
    const value = Number(input.value);
    if (!Number.isFinite(value)) return;
    remindersMessage = '';
    noticeMinutes = Math.min(120, Math.max(1, Math.floor(value)));
    loadReminders({ leadMinutes: noticeMinutes });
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
    selectedNodes = selection?.length ? selection : null;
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

  function confirmPreset(action) {
    pendingAction = action;
    confirmation.showModal();
  }

  function save(confirmed = false) {
    const name = presetName.trim();
    if (!name) return;
    const existing = presets.find(item => item.name.toLowerCase() === name.toLowerCase());
    if (existing && !confirmed) return confirmPreset('replace');
    const updated = saveArbitrationPreset(presets, name, filters);
    if (updated === presets) {
      presetStatus = 'Limite de 100 préréglages atteinte. Supprime un préréglage avant d’en ajouter un autre.';
      return;
    }
    presets = updated;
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
    const available = new Set(nodes.map(([id]) => id));
    const valid = preset.nodes?.filter(id => available.has(id)) ?? [];
    setFilters({ ...preset, nodes: valid.length ? valid : null });
    presetStatus = preset.nodes?.length && !valid.length
      ? 'Aucun nœud enregistré dans la rotation actuelle. Filtre de nœuds désactivé.'
      : 'Préréglage appliqué.';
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
  <h2 id="arbitration-title" class="sr-only">Arbitrages</h2>
  {#if warning}<p class="notice" role="status">{warning}</p>{/if}
  {#if busy && !data}<p role="status">Chargement du calendrier…</p>{/if}
  {#if !busy && !data}<button type="button" onclick={refresh}>Actualiser le calendrier</button>{/if}
  {#if data}
    <div class="arbitration-layout">
    <div class="arbitration-grid">
    <aside class="arbitration-sidebar" aria-labelledby="arbitration-nodes">
      <div class="nodes-heading">
        <h3 id="arbitration-nodes">Nœuds</h3>
        <span>{nodeSelection === null ? number.format(nodes.length) :
          number.format(nodes.filter(([id]) => nodeSelection.has(id)).length) + '/' + number.format(nodes.length)}</span>
      </div>
      <div class="arbitration-node-search">
        <label for="arbi-query" class="sr-only">Rechercher un nœud ou une mission</label>
        <input id="arbi-query" type="search" maxlength="160" placeholder="Rechercher un nœud…"
          bind:value={query} oninput={() => goTo(0)} onchange={persist}>
      </div>
      <ul class="node-list">
        {#each shownNodes as [id, node] (id)}
          {@const active = nodeSelection?.has(id) ?? false}
          <li class:chosen={active}>
            <label class="inline"><input type="checkbox" checked={active} aria-label={node.node}
              onchange={() => setNodes(toggleArbitrationNode(selectedNodes, id, []))}>
              <span>{node.node}{#if node.mission}<small>{node.mission}</small>{/if}</span></label>
            {#if node.faction}<span class="faction-dot" data-faction={node.faction} title={node.faction}></span>{/if}
            <button type="button" class="favorite" aria-label={'Favori · ' + node.node} aria-pressed={starred.has(id)}
              disabled={reminders?.favoriteEnabled && remindersBusy}
              onclick={() => toggleFavorite(id)}>{@render bell(starred.has(id))}</button>
          </li>
        {:else}
          <li>Aucun nœud pour cette recherche.</li>
        {/each}
      </ul>
      <div class="node-buttons">
        <button type="button" onclick={() => setNodes(nodes.map(([id]) => id))}>Tous les nœuds</button>
        <button type="button" onclick={() => setNodes(null)}>Effacer la sélection</button>
      </div>
    <section class="arbitration-panel" aria-label="Préréglages">
      <h3>Préréglages</h3>
      <div class="arbitration-presets">
          <label for="arbi-presets" class="sr-only">Préréglage</label>
          <select id="arbi-presets" bind:value={selected} disabled={!presets.length}>
            <option value="">Sélectionner</option>
            {#each presets as preset (preset.name)}<option value={preset.name}>{preset.name}</option>{/each}
          </select>
          <div class="preset-actions">
            <button type="button" onclick={apply} disabled={!selected}>Appliquer</button>
            <button type="button" onclick={() => confirmPreset('delete')} disabled={!selected}>Supprimer</button>
          </div>
          <form class="preset-actions" onsubmit={(event) => { event.preventDefault(); save(); }}>
            <label for="arbi-save" class="sr-only">Nom du préréglage</label>
            <input id="arbi-save" maxlength="60" placeholder="Nom du préréglage…" bind:value={presetName}>
            <button type="submit" disabled={!presetName.trim()}>Enregistrer</button>
          </form>
      </div>
      {#if presetStatus}<p role="status">{presetStatus}</p>{/if}
      <dialog bind:this={confirmation} aria-labelledby="preset-confirmation">
        <form method="dialog">
          <p id="preset-confirmation">{pendingAction === 'delete'
            ? 'Supprimer le préréglage « ' + selected + ' » ?'
            : 'Remplacer le préréglage « ' + presetName.trim() + ' » ?'}</p>
          <div class="preset-actions">
            <button>Annuler</button>
            <button onclick={() => pendingAction === 'delete' ? removePreset() : save(true)}>Confirmer</button>
          </div>
        </form>
      </dialog>
    </section>
    </aside>
    <div class="arbitration-schedule">
    <div class="arbitration-toolbar">
      <label for="arbi-days" class="sr-only">Période</label>
      <select id="arbi-days" bind:value={days} onchange={changeFilters}>
        {#each DAYS as length}<option value={length}>{length} jours</option>{/each}
      </select>
      <span id="arbitration-results" role="status">{number.format(rows.length)} créneau{rows.length === 1 ? '' : 'x'}</span>
      {#if Number.isFinite(data.source)}
        <span title={'browse.wf · ' + worldDate.format(data.source)}>Mis à jour il y a {secondsRemaining(now, data.source)}</span>
      {/if}
      <button class="copy-slots" type="button" disabled={!exportRows.length || exportBusy} onclick={() => shareImage()}>
        Copier l’image ({exportRows.length})
      </button>
      <label class="notice-lead" title="Anticipation du rappel">
        {@render bell(false)}
        <input aria-label="Minutes avant le début" type="number" min="1" max="120" required
          disabled={!reminders || remindersBusy} bind:value={noticeMinutes}
          onchange={(event) => changeLeadTime(event.currentTarget)}>
        min avant
      </label>
    </div>
    {#if search.unknown.length}<p class="search-miss">Termes non reconnus · {search.unknown.join(', ')}</p>{/if}
    <details class="arbitration-options">
    <summary>Filtres et rappels</summary>
    <button class="schedule-refresh" type="button" disabled={busy} onclick={refresh}>Actualiser le calendrier</button>
    <search class="arbitration-filters" aria-label="Filtrer les arbitrages">
      <label for="arbi-node">Limiter les nœuds affichés<input id="arbi-node" type="search" bind:value={nodeQuery}></label>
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
    <div class="node-filters">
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
    </div>
    <div class="arbitration-export" aria-label="Partager les créneaux">
      <button type="button" disabled={!exportRows.length || exportBusy} onclick={() => shareImage(true)}>Enregistrer le PNG</button>
      <button type="button" disabled={!exportSelection.size} onclick={() => { exportSelection = new Set(); exportStatus = ''; }}>Effacer la sélection</button>
    </div>
    </details>
    <span class="arbitration-status" role="status">{remindersMessage}</span>
    <span class="arbitration-status" role="status">{exportStatus}</span>
    {#if paged.length}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex (Scrollable results need a keyboard focus target.) -->
      <div class="inventory-table arbitration-table" bind:this={table} tabindex="0" role="region" aria-labelledby="arbitration-results">
        <table>
          <colgroup><col class="hour-column"><col><col><col class="faction-column"><col class="countdown-column">
            <col class="action-column"><col class="action-column"></colgroup>
          <thead><tr><th scope="col">Heure locale</th><th scope="col">Nœud</th><th scope="col">Mission</th><th scope="col">Faction</th>
            <th scope="col" class="slot-time">Créneau</th><th scope="col"><span class="sr-only">Rappel</span></th><th scope="col"><span class="sr-only">Image</span></th></tr></thead>
          {#each dayGroups as [label, entries] (label)}
          <tbody>
            <tr class="arbitration-day"><th scope="rowgroup" colspan="7">{label}</th></tr>
            {#each entries as row (arbitrationSlotKey(row))}
              {@const reminder = noticeRows.get(arbitrationSlotKey(row))}
              <tr class:chosen={exportSelection.has(arbitrationSlotKey(row))}>
                <td><time datetime={new Date(row.epochMs).toISOString()}>{time.format(row.epochMs)}</time></td>
                <th scope="row">{row.node}{#if starred.has(row.nodeId)}<span class="favorite-mark" title="Favori">{@render bell(true)}</span>{/if}</th><td>{row.mission ?? '—'}</td>
                <td><span class="faction-label" data-faction={row.faction}>{row.faction ?? '—'}</span></td>
                <td class="slot-time" class:current={row.epochMs <= now}>
                  {row.epochMs <= now ? 'En cours · ' + secondsRemaining(row.epochMs + HOUR, now) : secondsRemaining(row.epochMs, now)}
                </td>
                <td>{#if reminder?.sent}Traité
                  {:else if row.epochMs > now}
                    <button type="button" disabled={!reminders || remindersBusy} aria-pressed={Boolean(reminder)}
                      aria-label={'Rappel · ' + row.node + ' · ' + day.format(row.epochMs) + ' · ' + time.format(row.epochMs)}
                      title={reminder ? 'Retirer le rappel' : 'Activer le rappel'} class="slot-reminder"
                      onclick={() => changeNotice(row)}>{@render bell(Boolean(reminder))}</button>
                  {:else}—{/if}</td>
                <td><input type="checkbox" checked={exportSelection.has(arbitrationSlotKey(row))}
                  aria-label={'Inclure ' + row.node + ' · ' + day.format(row.epochMs) + ' · ' + time.format(row.epochMs)}
                  onchange={() => toggleExport(row)}></td>
              </tr>
            {/each}
          </tbody>
          {/each}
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
    </div>
    </div>
    </div>
  {/if}
</section>

{#snippet bell(active)}
  <svg viewBox="0 0 24 24" width="14" height="14" fill={active ? "currentColor" : "none"} stroke="currentColor"
    stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
    <path d="M6 8a6 6 0 0 1 12 0c0 7 3 9 3 9H3s3-2 3-9" /><path d="M10.3 21a1.94 1.94 0 0 0 3.4 0" />
  </svg>
{/snippet}

<style>
  .arbitration-layout { container: arbitration / inline-size; }
  .arbitration-grid { display: grid; grid-template-columns: minmax(0, 1fr); align-items: start; gap: 1.25rem; }
  @container arbitration (inline-size >= 56rem) {
    .arbitration-grid { grid-template-columns: 18rem minmax(0, 1fr); }
  }
  .arbitration-sidebar, .arbitration-schedule { min-inline-size: 0; }
  .arbitration-sidebar { background: transparent; padding: 0; border: 0; }
  .nodes-heading { display: flex; justify-content: space-between; align-items: center; color: var(--muted); font-size: var(--type-small); }
  .nodes-heading h3 { margin: 0; font-size: inherit; letter-spacing: .06em; text-transform: uppercase; }
  .arbitration-node-search { margin-block: .5rem; }
  .arbitration-node-search input { inline-size: 100%; }
  .node-list input[type='checkbox'] { accent-color: var(--accent); }
  .node-buttons { display: flex; gap: .5rem; margin-block: .5rem; }
  .node-buttons button { flex: 1 1 0; }
  .arbitration-filters {
    display: flex; flex-wrap: wrap; align-items: end; gap: .55rem;
    margin-block: .8rem;
  }
  .arbitration-toolbar, .arbitration-export { display: flex; align-items: center; flex-wrap: wrap; gap: .55rem; }
  .arbitration-toolbar, .arbitration-options { margin-block-end: .5rem; }
  .arbitration-options[open] { border-block: 1px solid var(--border); padding-block: .5rem; }
  .schedule-refresh { margin-block-start: .45rem; }
  .arbitration-export { margin-block: .65rem .15rem; }
  .copy-slots { margin-inline-start: auto; }
  .arbitration-toolbar :is(button, input, select), .arbitration-node-search input, .node-buttons button,
  .arbitration-presets :is(input, button, select) { padding: .3rem .55rem; font-size: var(--type-small); }
  .arbitration-toolbar > span, .notice-lead, .arbitration-options summary { color: var(--muted); font-size: var(--type-small); }
  .notice-lead { display: inline-flex; align-items: center; white-space: nowrap; gap: .3rem; }
  .notice-lead input { inline-size: 3.4rem; }
  .arbitration-status { display: block; padding-block-end: .45rem; color: var(--muted); font-size: var(--type-small); }
  .arbitration-status:empty { display: none; }
  .search-miss { color: var(--warning); font-size: var(--type-small); margin-block: .3rem; }
  label { display: grid; gap: .25rem; min-inline-size: 0; color: var(--muted); }
  select, input { max-inline-size: 100%; }
  summary { cursor: pointer; }
  .inline { display: flex; align-items: center; gap: .45rem; }
  .node-filters { margin-block: .8rem; }
  .arbitration-panel { margin-block: .8rem; padding: .5rem; border: 1px solid var(--border); border-radius: .4rem; }
  .arbitration-panel h3 { margin: 0 0 .45rem; font-size: var(--type-small); letter-spacing: .04em; color: var(--muted); text-transform: uppercase; }
  .arbitration-panel dialog { color: inherit; background: var(--panel); border: 1px solid var(--border); border-radius: .6rem; max-width: min(26rem, 90vw); overflow-wrap: anywhere; }
  .arbitration-panel dialog::backdrop { background: rgb(0 0 0 / .55); }
  .arbitration-panel dialog p { margin: 0 0 1rem; }
  .arbitration-presets { display: grid; min-inline-size: 0; gap: .4rem; }
  .preset-actions { display: flex; gap: .35rem; }
  .preset-actions button, .preset-actions input { min-inline-size: 0; flex: 1 1 auto; }
  .preset-actions button { flex-shrink: 0; }
  .node-list { max-block-size: min(26rem, 50vh); overflow: auto; margin: .55rem 0 0; padding: 0; list-style: none; border: 1px solid var(--border); border-radius: .45rem; }
  @container arbitration (inline-size >= 56rem) {
    .arbitration-sidebar { display: flex; flex-direction: column; block-size: max(28rem, calc(100dvh - 13rem)); }
    .node-list { flex: 1 1 12rem; min-block-size: 0; max-block-size: none; }
  }
  .node-list li { display: flex; align-items: center; gap: .45rem; padding: .3rem .5rem; border-block-end: 1px solid var(--border); }
  .node-list li .inline { flex: 1 1 auto; min-inline-size: 0; cursor: pointer; color: inherit; font-size: var(--type-small); }
  .node-list li .inline small { display: block; color: var(--muted); font-size: var(--type-small); }
  .node-list li .inline input { flex-shrink: 0; }
  .favorite, .slot-reminder { display: inline-grid; place-items: center; flex: 0 0 auto; padding: .2rem; background: transparent; color: var(--muted); border-color: transparent; }
  .favorite[aria-pressed='true'], .favorite-mark { color: var(--warning); }
  .favorite-mark { display: inline-flex; margin-inline-start: .25rem; vertical-align: middle; }
  .slot-reminder[aria-pressed='true'] { color: var(--accent); }
  .arbitration-table { max-block-size: 55vh; }
  .arbitration-table table { min-inline-size: 34rem; }
  .hour-column { inline-size: 6rem; }
  .faction-column { inline-size: 7rem; }
  .countdown-column { inline-size: 8.5rem; }
  .action-column { inline-size: 2rem; }
  .arbitration-table thead th { font-size: var(--type-small); text-transform: uppercase; color: var(--muted); }
  .arbitration-table tbody :is(td, th) { padding: .3rem .55rem; }
  .arbitration-day th { background: var(--control); color: var(--muted); font-size: var(--type-small); text-transform: uppercase; }
  .arbitration-table time { font-family: var(--electron-display, inherit); white-space: nowrap; }
  .chosen { background: var(--nav-selected); }
  .slot-time { text-align: end; white-space: nowrap; font-variant-numeric: tabular-nums; }
  .slot-time.current { color: var(--success); }
  .faction-dot { inline-size: .5rem; block-size: .5rem; flex-shrink: 0; border-radius: 50%; background: var(--faction, var(--muted)); }
  .faction-label { display: inline-block; padding: .14rem .35rem; border-radius: .25rem; background: var(--control); font-size: var(--type-small); }
  .faction-label[data-faction] { color: var(--faction, inherit); }
  [data-faction*="grineer" i] { --faction: var(--electron-danger); }
  [data-faction*="corpus" i] { --faction: var(--electron-blue); }
  [data-faction*="infest" i] { --faction: var(--success); }
  [data-faction*="corromp" i], [data-faction*="corrupt" i] { --faction: var(--warning); }
</style>
