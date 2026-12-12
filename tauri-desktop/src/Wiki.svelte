<script>
  import { invoke } from '@tauri-apps/api/core';
  import { onMount } from 'svelte';
  let { onItem, initialQuery = null } = $props();

  const modes = [['item', 'Objet'], ['place', 'Lieu'], ['enemy', 'Ennemi']];
  const placeholders = { item: 'Nom d’un objet', place: 'Nom d’un lieu ou d’un ennemi', enemy: 'Nom d’un ennemi' };
  const refinements = [['Intact', 'Intacte'], ['Exceptional', 'Exceptionnelle'], ['Flawless', 'Impeccable'], ['Radiant', 'Éclatante']];
  const savedKey = 'wfhelper.wiki.saved-searches';
  const format = new Intl.NumberFormat('fr-FR', { maximumFractionDigits: 4 });
  const rarityLabels = { Common: 'Commun', Uncommon: 'Peu commun', Rare: 'Rare', Legendary: 'Légendaire' };
  let mode = $state('item');
  let query = $state('');
  let submitted = $state.raw(null);
  let data = $state.raw(null);
  let error = $state('');
  let busy = $state(false);
  let table = $state(null);
  let resultHeading = $state(null);
  let bountyHeading = $state(null);
  let history = $state.raw([]);
  let openError = $state('');
  let allSpawnNodes = $state(false);
  let saved = $state({ item: [], place: [], enemy: [] });
  let savedError = $state('');
  let refinement = $state('Intact');
  let searchInput = $state(null);
  let pendingSearch;
  let request = 0;
  let composing = false;
  const bounty = $derived((submitted ?? initialQuery)?.bounty);
  const isSaved = $derived(saved[mode].some((entry) => entry.toLowerCase() === query.trim().toLowerCase()));

  onMount(() => {
    try {
      const entries = JSON.parse(localStorage.getItem(savedKey) ?? '{}');
      for (const [key] of modes) {
        if (Array.isArray(entries?.[key])) {
          saved[key] = entries[key].filter((value) => typeof value === 'string' && value.trim() && value.length <= 120);
        }
      }
    } catch { savedError = 'Les recherches enregistrées sont indisponibles.'; }
    if (initialQuery) {
      query = initialQuery.name;
      mode = initialQuery.mode === 'place' ? 'place' : 'item';
      void search({ query, mode, exact: initialQuery.exact ?? true, itemId: initialQuery.id, bounty: initialQuery.bounty }, 0, false, true, initialQuery.refinement);
    }
    return () => {
      clearTimeout(pendingSearch);
      request += 1;
    };
  });

  function saveSearches(entries) {
    const next = { ...saved, [mode]: entries };
    try {
      localStorage.setItem(savedKey, JSON.stringify(next));
      saved = next;
      savedError = '';
    } catch { savedError = 'Impossible d’enregistrer la modification des recherches.'; }
  }

  function runSearch(text) {
    clearTimeout(pendingSearch);
    if (!text.trim()) return;
    query = text;
    openError = '';
    search({ query: text.trim(), mode }).then((ok) => { if (ok) history = []; });
  }

  function resetResults() {
    clearTimeout(pendingSearch);
    request += 1;
    busy = false;
    data = null;
    submitted = null;
    history = [];
    error = '';
    openError = '';
  }

  function scheduleSearch() {
    resetResults();
    if (!composing && query.trim()) pendingSearch = setTimeout(() => runSearch(query), 250);
  }

  function selectMode(next) {
    if (mode === next) return;
    mode = next;
    resetResults();
    runSearch(query);
  }

  async function search(criteria, page = 0, reload = false, focusDetail = false, preferredRefinement = 'Intact') {
    if (!criteria.query.trim()) return false;
    const active = ++request;
    busy = true;
    error = '';
    try {
      const result = await invoke('wiki_search', {
        query: criteria.query, mode: criteria.mode, itemId: criteria.itemId, exact: criteria.exact ?? false, page, reload,
      });
      if (active !== request) return false;
      data = result;
      if (criteria !== submitted) {
        refinement = preferredRefinement;
        allSpawnNodes = false;
      }
      submitted = criteria;
      if (!data.relic?.[refinement]) refinement = refinements.find(([key]) => data.relic?.[key])?.[0] ?? 'Intact';
      if (table) table.scrollTop = 0;
      if (focusDetail) requestAnimationFrame(() => (criteria.bounty ? bountyHeading : resultHeading)?.focus());
      return true;
    } catch (reason) {
      if (active === request) error = String(reason);
      return false;
    } finally { if (active === request) busy = false; }
  }

  async function showDetail(query, mode) {
    if (busy) return;
    const previous = { data, submitted, refinement, allSpawnNodes, scroll: table?.scrollTop ?? 0 };
    openError = '';
    if (await search({ query, mode, exact: true }, 0, false, true)) {
      history = [...history.slice(-19), previous];
    }
  }

  function backToResults() {
    if (!history.length || busy) return;
    const previous = history.at(-1);
    ({ data, submitted, refinement, allSpawnNodes } = previous);
    history = history.slice(0, -1);
    error = '';
    openError = '';
    requestAnimationFrame(() => {
      resultHeading?.focus({ preventScroll: true });
      if (table) table.scrollTop = previous.scroll;
    });
  }

  async function openWiki(page, acquisition, relic) {
    openError = '';
    try { await invoke('wiki_open_page', { page, acquisition, relic }); }
    catch (reason) { openError = String(reason); }
  }
</script>

<div class="wiki-view">
<header>
  <div><h1>Wiki</h1><p>Tables de butin · WFCD</p></div>
  <button disabled={busy || !submitted} onclick={() => search(submitted, data.page, true)}>Actualiser les tables</button>
</header>

<search aria-label="Recherche dans les tables de butin">
  <form class="wiki-search" onsubmit={(event) => {
    event.preventDefault();
    if (!composing && !busy) runSearch(query);
  }}>
    <div class="wiki-query">
      <label class="sr-only" for="wiki-query">Nom à rechercher</label>
      <input id="wiki-query" name="query" type="search" bind:value={query} bind:this={searchInput} maxlength="120"
        placeholder={placeholders[mode]} autocomplete="off" spellcheck="false"
        oncompositionstart={() => { composing = true; resetResults(); }}
        oncompositionend={() => { composing = false; scheduleSearch(); }}
        oninput={scheduleSearch}
        onkeydown={(event) => { if (event.key === 'Enter' && (event.isComposing || event.keyCode === 229)) event.preventDefault(); }} />
      {#if query}
        <button type="button" class="query-clear" aria-label="Effacer la recherche" onclick={() => {
          query = '';
          resetResults();
          searchInput?.focus();
        }}>×</button>
      {/if}
    </div>
    <button type="button" class="wiki-star" disabled={!query.trim() || isSaved} class:saved={isSaved}
      aria-label={isSaved ? 'Recherche enregistrée' : 'Enregistrer la recherche'}
      title={isSaved ? 'Recherche enregistrée' : 'Enregistrer la recherche'}
      onclick={() => saveSearches([...saved[mode], query.trim()])}>★
    </button>
    <div class="wiki-modes" role="group" aria-label="Rechercher par">
      {#each modes as [key, label] (key)}
        <button type="button" data-wiki-mode={key} aria-pressed={mode === key} onclick={() => selectMode(key)}>{label}</button>
      {/each}
    </div>
    <button type="submit" class="sr-only" disabled={busy || !query.trim()}>Rechercher</button>
  </form>
  <div class="wiki-saved">
    {#if saved[mode].length}
      <ul aria-label="Recherches enregistrées">
        {#each saved[mode] as entry}
          <li>
            <button type="button" disabled={busy} onclick={() => runSearch(entry)}>{entry}</button>
            <button type="button" onclick={() => saveSearches(saved[mode].filter((value) => value !== entry))}
              aria-label={'Retirer la recherche ' + entry}>×</button>
          </li>
        {/each}
      </ul>
    {/if}
  </div>
  {#if savedError}<p class="notice" role="alert">{savedError}</p>{/if}
</search>

{#if bounty}
  <section class="wiki-details" aria-labelledby="wiki-bounty-source">
    <h2 id="wiki-bounty-source" tabindex="-1" bind:this={bountyHeading}>Mise à prix sélectionnée</h2>
    <p>{bounty.syndicate} · {bounty.job}{#if bounty.levels?.length} · Niveaux {bounty.levels.join('–')}{/if}</p>
    <dl>
      <dt>Étape</dt><dd>{bounty.stage ?? 'Inconnue'}{#if bounty.rotation} · Rotation {bounty.rotation}{/if}</dd>
      <dt>Rareté</dt><dd>{rarityLabels[bounty.rarity] ?? bounty.rarity ?? 'Inconnue'}</dd>
      <dt>Chance</dt><dd>{bounty.chance == null ? 'Inconnue' : format.format(bounty.chance) + ' %'}</dd>
    </dl>
  </section>
{/if}

{#if busy && !data}<p class="wiki-placeholder" role="status">Recherche dans les tables de butin…</p>{/if}
{#if error}<p class="notice" role="alert">{data ? 'Résultats précédents conservés · ' : ''}{error}</p>{/if}
{#if !data && !busy && !error}<p class="wiki-placeholder">Saisis un nom pour chercher dans les tables de butin.</p>{/if}
{#if data}
  {#if data.spawn_nodes?.length}
    <section class="wiki-details spawn-panel" aria-label="Lieux d’apparition" data-wiki-spawn-panel>
      <header class="spawn-heading">
        {#if !submitted.exact || submitted.mode !== 'enemy'}
          <button type="button" class="wiki-link" disabled={busy} onclick={() => showDetail(data.enemy?.name ?? submitted.query, 'enemy')}>{data.enemy?.name ?? submitted.query}</button>
        {:else}
          <strong>{data.enemy?.name ?? submitted.query}</strong>
        {/if}
        <span>Lieux d’apparition</span>
      </header>
      <p class="spawn-planets"><strong>Planètes</strong> {[...new Set(data.spawn_nodes.map(row => row.planet))].join(', ')}</p>
      <!-- svelte-ignore a11y_no_noninteractive_tabindex (Scrollable results need a keyboard focus target.) -->
      <div class="inventory-table wiki-table" role="region" aria-label="Nœuds du Réseau stellaire" tabindex="0">
        <table>
          <caption class="sr-only">Nœuds du Réseau stellaire référencés pour cet ennemi</caption>
          <thead><tr><th scope="col">Planète</th><th scope="col">Nœud</th><th scope="col">Mission</th><th scope="col">Niveaux</th></tr></thead>
          <tbody>
            {#each (allSpawnNodes ? data.spawn_nodes : data.spawn_nodes.slice(0, 12)) as row (row.id)}
              <tr data-enemy-node-row={row.id}><td>{row.planet}</td><th scope="row">{row.node}</th>
                <td>{row.mission}{row.darkSector ? ' · Secteur obscur' : ''}</td>
                <td>{row.minLevel}–{row.maxLevel}</td></tr>
            {/each}
          </tbody>
        </table>
      </div>
      {#if data.spawn_nodes.length > 12}
        <button type="button" class="wiki-link spawn-toggle" aria-expanded={allSpawnNodes} onclick={() => { allSpawnNodes = !allSpawnNodes; }}>
          {allSpawnNodes ? 'Réduire la liste' : 'Afficher les ' + data.spawn_nodes.length + ' nœuds'}
        </button>
      {/if}
    </section>
  {/if}
  {#if submitted.exact}
    <section class="wiki-details" aria-labelledby="wiki-detail">
      <div class="detail-title">
        <h2 id="wiki-detail">{data.enemy?.name ?? submitted.query}</h2>
        <div>
          {#if history.length}<button type="button" disabled={busy} onclick={backToResults}>Retour</button>{/if}
          <button type="button" onclick={() => openWiki(data.enemy?.link ?? submitted.query, null, Boolean(data.relic))}>Ouvrir sur le Wiki</button>
          {#if onItem && data.item_links?.inventory}
            <button type="button" onclick={() => onItem('Inventaire', data.item_links.inventory)}
              aria-label={'Voir dans l’inventaire · ' + data.item_links.inventory.name}>Voir dans l’inventaire</button>
          {/if}
          {#if onItem && data.item_links?.mastery}
            <button type="button" onclick={() => onItem('Maîtrise', data.item_links.mastery)}
              aria-label={'Voir dans la maîtrise · ' + data.item_links.mastery.name}>Voir dans la maîtrise</button>
          {/if}
        </div>
      </div>
      {#if data.enemy}
        {@const enemy = data.enemy}
        <p>{[enemy.faction, enemy.class, enemy.baseLevel == null ? null : 'Niveau de base ' + enemy.baseLevel,
          enemy.scans == null ? null : 'Scans du Codex ' + enemy.scans].filter(Boolean).join(' · ')}</p>
        {#if enemy.description}<p>{enemy.description}</p>{/if}
        {#if enemy.planets.length || enemy.tiles.length || enemy.missions.length}
          <details open>
            <summary>Lieux renseignés dans le Codex</summary>
            {#if enemy.planets.length}<p>Planètes · {enemy.planets.join(', ')}</p>{/if}
            {#if enemy.tiles.length}<p>Décors · {enemy.tiles.join(', ')}</p>{/if}
            {#if enemy.missions.length}<p>Missions · {enemy.missions.join(', ')}</p>{/if}
          </details>
        {/if}
      {/if}
    </section>
  {/if}
  {#if openError}<p class="notice" role="alert">{openError}</p>{/if}
  {#if data.relic}
    <h3 id="wiki-results" tabindex="-1" bind:this={resultHeading}>Récompenses de la relique</h3>
    <div class="wiki-relic-controls">
      <label>Raffinement<select bind:value={refinement}>
        {#each refinements as [key, label] (key)}{#if data.relic[key]}<option value={key}>{label}</option>{/if}{/each}
      </select></label>
      {#if data.has_relic_sources}<button type="button" disabled={busy} onclick={() => showDetail(submitted.query, 'item')}>Où obtenir cette relique ?</button>{/if}
    </div>
    <!-- svelte-ignore a11y_no_noninteractive_tabindex (Scrollable results need a keyboard focus target.) -->
    <div class="inventory-table wiki-table relic-rewards" bind:this={table} tabindex="0" role="region" aria-labelledby="wiki-results">
      <table>
        <thead><tr><th scope="col">Récompense</th><th scope="col">Chance</th></tr></thead>
        <tbody>
          {#each data.relic[refinement] ?? [] as reward}
            <tr><th scope="row"><button class="wiki-link" type="button" disabled={busy} onclick={() => showDetail(reward.item, 'item')}
              aria-label={'Sources de ' + reward.item}>{reward.item}</button></th><td>{format.format(reward.chance)} %</td></tr>
          {/each}
        </tbody>
      </table>
    </div>
  {:else}
    <p id="wiki-results" role="status" tabindex="-1" bind:this={resultHeading}>{format.format(data.total)} résultat{data.total === 1 ? '' : 's'} · {submitted.query}</p>
    {#if data.rows.length === 0 && !data.spawn_nodes?.length}<p class="wiki-placeholder">Aucun résultat pour « {submitted.query} ».</p>{/if}
  {/if}
  {#if !data.relic && data.rows.length}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex (Scrollable results need a keyboard focus target.) -->
    <div class="inventory-table wiki-table" bind:this={table} tabindex="0" role="region" aria-labelledby="wiki-results">
      <table>
        <thead><tr><th scope="col">Objet</th><th scope="col">Source du butin</th><th scope="col">Rareté et chance</th></tr></thead>
        <tbody>
          {#each data.rows as row}
            <tr>
              <th scope="row">
                {#if submitted.exact && submitted.mode === 'item'}
                  {row.item}
                {:else}
                  <button class="wiki-link" type="button" disabled={busy} onclick={() => showDetail(row.item_query, 'item')}
                    aria-label={'Sources de ' + row.item}>{row.item}</button>
                {/if}
                {#if row.item_is_relic && !submitted.exact}
                  <button class="wiki-link wiki-source" type="button" disabled={busy} onclick={() => showDetail(row.item_query, 'place')}
                    aria-label={'Récompenses de ' + row.item}>Récompenses<span class="visually-hidden"> de {row.item}</span></button>
                {/if}
              </th>
              <td>
                <span class="source-kind">{row.kind}{row.mode ? ' · ' + row.mode : ''}</span>
                {#if submitted.exact && submitted.mode === row.place_mode}
                  {row.place}
                {:else}
                  <button class="wiki-link" type="button" disabled={busy} onclick={() => showDetail(row.place_query, row.place_mode)}
                    aria-label={'Détail de ' + row.place}>{row.place}</button>
                {/if}
                {#if row.has_acquisition_source}
                  <button class="wiki-link wiki-source" type="button" onclick={() => openWiki(row.item_query, row.place_query)}
                    aria-label={'Notes officielles · ' + row.item}>Notes officielles</button>
                {/if}
              </td>
              <td>
                {#if row.rarity}<strong class="drop-rarity">{rarityLabels[row.rarity] ?? row.rarity}</strong>{/if}
                {#if row.standing !== null}
                  {format.format(row.standing)} points de réputation
                {:else if row.kind === 'Syndicat'}
                  Coût inconnu
                {:else}
                  {row.chance === null ? '—' : format.format(row.chance) + ' %'}
                {/if}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
    {#if data.pages > 1}
      <div class="inventory-pages" aria-label="Pages des résultats">
        <button disabled={busy || data.page === 0} onclick={() => search(submitted, data.page - 1)}>Précédente</button>
        <span>{data.page + 1} / {data.pages}</span>
        <button disabled={busy || data.page + 1 === data.pages} onclick={() => search(submitted, data.page + 1)}>Suivante</button>
      </div>
    {/if}
  {/if}
{/if}
</div>

<style>
  .wiki-view { max-inline-size: 1040px; margin-inline: auto; }
  .wiki-search { display: flex; flex-wrap: wrap; align-items: stretch; gap: .5rem; margin-block: 1rem .7rem; }
  .wiki-query { flex: 1 1 min(100%, 240px); min-inline-size: 0; position: relative; }
  .wiki-query input { padding-inline-end: 2rem; }
  .wiki-query input::-webkit-search-cancel-button { display: none; }
  .query-clear { position: absolute; inset-inline-end: .25rem; inset-block-start: 50%; transform: translateY(-50%); border: 0; background: transparent; padding: .2rem .4rem; }
  .wiki-modes { display: flex; max-inline-size: 100%; }
  .wiki-modes button { border-radius: 0; padding-inline: .5rem; }
  .wiki-modes button:first-child { border-start-start-radius: .4rem; border-end-start-radius: .4rem; }
  .wiki-modes button:last-child { border-start-end-radius: .4rem; border-end-end-radius: .4rem; }
  .wiki-modes button + button { border-inline-start: 0; }
  .wiki-star.saved { color: var(--accent); opacity: 1; }
  .wiki-saved, .wiki-saved ul, .wiki-saved li { display: flex; flex-wrap: wrap; gap: .3rem; align-items: start; }
  .wiki-saved ul { margin: 0; padding: 0; list-style: none; }
  label { color: var(--muted); }
  input { min-width: 0; inline-size: 100%; }
  .wiki-table { max-block-size: 55vh; }
  .wiki-table table { min-inline-size: min(100%, 33rem); }
  .wiki-table th, .wiki-table td { padding: .35rem .65rem; overflow-wrap: anywhere; }
  .wiki-table thead th { color: var(--muted); font-size: .78rem; letter-spacing: .04em; text-transform: uppercase; }
  .wiki-placeholder { border: 1px dashed var(--border); border-radius: .55rem; padding: 1.3rem .65rem; background: var(--panel); text-align: center; }
  .wiki-relic-controls { display: flex; flex-wrap: wrap; gap: .6rem; align-items: end; margin-block: .6rem; }
  .wiki-relic-controls label { display: grid; gap: .25rem; }
  .relic-rewards table { min-inline-size: 0; }
  .relic-rewards thead { position: sticky; inset-block-start: 0; z-index: 1; background: var(--panel); }
  tbody th { position: sticky; inset-inline-start: 0; background: var(--panel); }
  td:last-child { font-variant-numeric: tabular-nums; }
  .wiki-link { border: 0; background: transparent; padding: 0; color: inherit; text-align: start; text-underline-offset: .15em; }
  .wiki-link:hover { color: var(--accent); text-decoration: underline; }
  .wiki-source { display: block; margin-block-start: .2rem; }
  .source-kind { display: inline-block; margin-inline-end: .35rem; padding-inline: .25rem; border: 1px solid var(--border); border-radius: .2rem; color: var(--muted); font-size: .72rem; }
  .drop-rarity { display: inline-block; margin-inline-end: .35rem; color: var(--accent); }
  .wiki-details { margin-block: 1rem; padding: 1rem; background: var(--panel); border: 1px solid var(--border); border-radius: .6rem; }
  .spawn-panel { padding: .65rem .8rem; }
  .spawn-heading { display: flex; flex-wrap: wrap; justify-content: start; align-items: baseline; gap: .35rem .65rem; }
  .spawn-heading > span, .spawn-planets strong { color: var(--muted); font-size: .78rem; letter-spacing: .04em; text-transform: uppercase; }
  .spawn-planets strong { margin-inline-end: .35rem; }
  .spawn-panel .wiki-table { margin-block-start: .6rem; }
  .spawn-toggle { margin-block-start: .45rem; color: var(--accent); }
  .detail-title, .detail-title > div { display: flex; flex-wrap: wrap; align-items: start; justify-content: space-between; gap: .45rem; }
  details { margin-block-start: .65rem; }
  summary { cursor: pointer; }
</style>
