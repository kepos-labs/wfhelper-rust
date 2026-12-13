<script>
  import { invoke } from '@tauri-apps/api/core';
  import { onMount } from 'svelte';
  import { dropRarityColour } from '../../src/lib/dropDisplay.ts';
  import SpawnNodes from './WikiSpawnNodes.svelte';
  import RelicImage from './RelicImage.svelte';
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
  let spawn = $state.raw(null);
  let enemyDialog = $state(null);
  let selectedEnemy = $state.raw(null);
  let enemyName = $state('');
  let drops = $state.raw(null);
  function inspectEnemy(name, info = null) {
    selectedEnemy = info;
    enemyName = name;
    openError = '';
    drops = invoke('wiki_search', { query: name, mode: 'place', codexOrder: true, page: 0, reload: false });
    if (!info) {
      const current = drops;
      void invoke('wiki_search', { query: name, mode: 'spawn', page: 0, reload: false })
        .then(result => { if (drops === current && result?.enemy) selectedEnemy = result; })
        .catch(() => {});
    }
    enemyDialog.showModal();
    requestAnimationFrame(() => enemyDialog?.querySelector('.detail-close')?.focus());
  }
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
    spawn = null;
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
    if (criteria !== submitted) {
      spawn = null;
      if (criteria.mode === 'place' && !criteria.exact) {
        // The bundled Codex remains usable while the drop table downloads.
        void invoke('wiki_search', { query: criteria.query, mode: 'spawn', page: 0, reload: false })
          .then(result => { if (active === request && result?.enemy) spawn = result; })
          .catch(() => {});
      }
    }
    busy = true;
    error = '';
    try {
      const result = await invoke('wiki_search', {
        query: criteria.query, mode: criteria.mode, itemId: criteria.itemId, exact: criteria.exact ?? false,
        component: criteria.mode === 'item' && !!criteria.itemId, page, reload,
      });
      if (active !== request) return false;
      data = result;
      if (criteria !== submitted) {
        refinement = preferredRefinement;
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
    const previous = { data, submitted, refinement, spawn, scroll: table?.scrollTop ?? 0 };
    openError = '';
    if (await search({ query, mode, exact: true }, 0, false, true)) {
      history = [...history.slice(-19), previous];
    } else if (data === previous.data && !busy) spawn = previous.spawn;
  }

  function backToResults() {
    if (!history.length || busy) return;
    const previous = history.at(-1);
    ({ data, submitted, refinement, spawn } = previous);
    history = history.slice(0, -1);
    error = '';
    openError = '';
    requestAnimationFrame(() => {
      resultHeading?.focus({ preventScroll: true });
      if (table) table.scrollTop = previous.scroll;
    });
  }

  async function openWiki(page, acquisition, relic, itemId) {
    openError = '';
    try { await invoke('wiki_open_page', { page, acquisition, relic, itemId }); }
    catch (reason) { openError = String(reason); }
  }
</script>

<div class="wiki-view">
<header>
  <div><h1>Tables de butin</h1><p>Recherche les lieux et les chances d’obtention de chaque objet de Warframe.</p></div>
  <button disabled={busy || !submitted} onclick={() => search(submitted, data.page, true)}>Actualiser les tables</button>
</header>

{#if data?.stale}
  <p role="status">{data.checked_at ? 'Actualisation indisponible · dernières tables de butin vérifiées.' : 'Tables de butin partielles · certaines sources peuvent manquer.'}</p>
{/if}
<search aria-label="Recherche dans les tables de butin">
  <form class="wiki-search" onsubmit={(event) => {
    event.preventDefault();
    if (!composing && !busy) runSearch(query);
  }}>
    <div class="wiki-query">
      <label class="sr-only" for="wiki-query">Nom à rechercher</label>
      <input id="wiki-query" data-search-focus name="query" type="search" bind:value={query} bind:this={searchInput} maxlength="120"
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
    {#if query.trim()}
      {@const page = spawn?.enemy?.name ?? query.trim()}
      <button type="button" class="wiki-link" data-wiki-search-link={page}
        onclick={() => openWiki(page)} aria-label={'Ouvrir sur le Wiki · ' + page}>↗ Wiki</button>
    {/if}
    <div class="wiki-modes" role="group" aria-label="Rechercher par">
      {#each modes as [key, label] (key)}
        <button type="button" data-wiki-mode={key} aria-pressed={mode === key} onclick={() => selectMode(key)}>{label}</button>
      {/each}
    </div>
    <button type="submit" class="sr-only" disabled={busy || !query.trim()}>Rechercher</button>
  </form>
  <div class="wiki-saved">
    {#if saved[mode].length}
      <span>Enregistrées</span>
      <ul aria-label="Recherches enregistrées">
        {#each saved[mode] as entry}
          <li class:active={query.trim() === entry}>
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

{#if spawn}
  <section class="wiki-details spawn-panel" aria-label="Lieux d’apparition" data-wiki-spawn-panel>
    <header class="spawn-heading">
      <button type="button" class="wiki-link" aria-haspopup="dialog" data-wiki-spawn-enemy={spawn.enemy.name}
        onclick={() => inspectEnemy(spawn.enemy.name, spawn)}>{spawn.enemy.name}</button>
      <span>Lieux d’apparition</span>
    </header>
    {#key spawn.enemy.name}<SpawnNodes info={spawn} />{/key}
  </section>
{/if}
{#if openError && !enemyDialog?.open}<p class="notice" role="alert">{openError}</p>{/if}
{#if busy && !data}<p class="wiki-placeholder" role="status">Recherche dans les tables de butin…</p>{/if}
{#if error}<p class="notice" role="alert">{data ? 'Résultats précédents conservés · ' : ''}{error}</p>{/if}
{#if !data && !busy && !error}<p class="wiki-placeholder">Saisis un nom pour chercher dans les tables de butin.</p>{/if}
{#if data}
  {#if submitted.exact}
    <section class="wiki-details" aria-labelledby="wiki-detail">
      <div class="detail-title">
        <h2 id="wiki-detail">{data.enemy?.name ?? submitted.query}</h2>
        <div>
          {#if history.length}<button type="button" disabled={busy} onclick={backToResults}>Retour</button>{/if}
          <button type="button" onclick={() => openWiki(data.enemy?.link ?? submitted.query, null, Boolean(data.relic),
            submitted.mode === 'item' ? submitted.itemId : undefined)}>Ouvrir sur le Wiki</button>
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
        {#key enemy.name}<SpawnNodes info={data} />{/key}
      {/if}
    </section>
  {/if}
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
    <p id="wiki-results" class:sr-only={!submitted.exact && data.pages <= 1} role="status" tabindex="-1" bind:this={resultHeading}>{format.format(data.total)} résultat{data.total === 1 ? '' : 's'} · {data.blueprint_source ? 'Sources du schéma · ' : ''}{submitted.query}</p>
    {#if !data.rows.length && !spawn && !data.enemy}<p class="wiki-placeholder">Aucun résultat pour « {submitted.query} ».</p>{/if}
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
                {:else if row.place_mode === 'enemy'}
                  <button class="wiki-link" type="button" disabled={busy} aria-haspopup="dialog"
                    onclick={() => inspectEnemy(row.place_query)}>{row.place}</button>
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
                {#if row.rarity}<strong class="drop-rarity" style:color={dropRarityColour(row.rarity)}>{rarityLabels[row.rarity] ?? row.rarity}</strong>{/if}
                {#if row.standing != null}
                  {format.format(row.standing)} points de réputation
                {:else if row.kind === 'Syndicat'}
                  Coût inconnu
                {:else}
                  <span class="chance">{row.chance == null ? (row.kind === 'Quête' ? 'Récompense de quête' : '—') : format.format(row.chance) + ' %'}</span>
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

<dialog bind:this={enemyDialog} class="detail-panel" aria-labelledby="wiki-detail-name"
  onclose={() => { selectedEnemy = null; drops = null; openError = ''; }}>
  {#if drops}
    {@const enemy = selectedEnemy?.enemy}
    {@const scans = enemy?.id && enemy.id === initialQuery?.codexEntry?.id ? initialQuery.codexEntry.scans : null}
    <div data-enemy-modal>
      <header class="enemy-title">
        {#if enemy?.image}<div class="art"><RelicImage image={enemy.image} size={108} /></div>{/if}
        <div class="identity">
          <h2 id="wiki-detail-name">{enemy?.name ?? enemyName}</h2>
          {#if enemy?.faction}<b>{enemy.faction}</b>{/if}
          {#if enemy?.class}<b class="level">{enemy.class === 'Melee' ? 'Mêlée' : enemy.class}</b>{/if}
          {#if enemy?.baseLevel != null}<b class="level">Niveau de base {enemy.baseLevel}</b>{/if}
          {#if enemy?.description}<p>{enemy.description}</p>{/if}
          {#if scans != null}
            <p>{format.format(scans)}{enemy.scans == null ? '' : ' / ' + format.format(enemy.scans)} scans</p>
          {:else if enemy?.scans != null}
            <p>{enemy.scans} scans requis pour le Codex</p>
          {/if}
        </div>
        <div>
          <button type="button" class="wiki-link" onclick={() => openWiki(enemyName)}>↗ Wiki</button>
          <button type="button" class="detail-close" aria-label="Fermer la fiche" onclick={() => enemyDialog.close()}>×</button>
        </div>
      </header>
      {#if openError}<p role="alert">{openError}</p>{/if}
      {#if selectedEnemy}<h3>Lieux d’apparition</h3><SpawnNodes info={selectedEnemy} />{/if}
      {#await drops}
        <p role="status">Recherche du butin…</p>
      {:then result}
        <h3>Butin</h3>
        {#if result.rows.length}
          <div class="inventory-table wiki-table">
            <table>
              <thead><tr><th>Objet</th><th>Source</th><th>Rareté</th></tr></thead>
              <tbody>
                {#each result.rows as row}
                  <tr><td><button type="button" class="wiki-link" disabled={busy}
                    onclick={() => { enemyDialog.close(); showDetail(row.item_query, 'item'); }}>{row.item}</button></td>
                    <td>{row.place}</td>
                    <td>{#if row.rarity}<strong class="drop-rarity" style:color={dropRarityColour(row.rarity)}>{rarityLabels[row.rarity] ?? row.rarity}</strong>{/if}
                    <span class="chance">{row.chance == null ? '—' : format.format(row.chance) + ' %'}</span></td></tr>
                {/each}
              </tbody>
            </table>
          </div>
        {:else}<p>Aucun butin répertorié.</p>{/if}
        {#if result.pages > 1}
          <button type="button" onclick={() => { enemyDialog.close(); mode = 'place'; runSearch(enemyName); }}>Tous les résultats</button>
        {/if}
      {:catch reason}<p role="alert">{String(reason)}</p>{/await}
    </div>
  {/if}
</dialog>

<style>
  .wiki-view { max-inline-size: 1040px; margin-inline: auto; padding-block: 1rem; }
  .wiki-view, dialog {
    --rarity-common: light-dark(#78572a,#c0a06a); --rarity-uncommon: light-dark(#55627a,#b0b8c8);
    --rarity-rare: var(--accent); --text-muted: var(--muted); }
  .wiki-view h1, .wiki-view header p, dialog h2 { margin: 0; }
  .wiki-view header p { color: var(--muted); font-size: max(12px, .875rem); margin-block-start: .25rem; }
  dialog { width: min(620px, calc(100vw - 2rem)); max-height: 85vh; background: var(--panel); color: inherit; border: 1px solid var(--border); border-radius: .75rem; padding: 1rem; }
  dialog::backdrop { background: rgb(0 0 0 / .6); }
  .enemy-title { display: flex; flex-wrap: wrap; align-items: flex-start; gap: .875rem; }
  .art { background: var(--control); border-radius: .625rem; overflow: hidden; display: flex; }
  .identity { flex: 1 1 12rem; }
  .identity p { margin: .25rem 0 0; color: var(--muted); font-size: max(12px, .875rem); }
  .identity b { display: inline-block; font: bold .7rem var(--electron-display); text-transform: uppercase; margin: .375rem .3rem 0 0; border-radius: .25rem; padding: .2rem .4rem; color: var(--success); background: color-mix(in srgb, currentColor 12%, transparent); }
  .identity .level { color: var(--warning); }
  dialog h3 { font: bold 1rem var(--electron-display); margin: 1.25rem 0 .65rem; }
  .enemy-title button { border: none; background: transparent; padding: .25rem; color: var(--muted); font-size: var(--type-small); }
  dialog .wiki-table { margin-block-start: 0; }
  .chance { color: var(--accent); }
  .wiki-search { display: flex; flex-wrap: wrap; align-items: stretch; gap: .5rem; margin-block: 1rem .7rem; }
  .wiki-query { flex: 1 1 min(100%, 240px); min-inline-size: 0; position: relative; }
  .wiki-query input { padding-inline-end: 2rem; }
  .wiki-query input::-webkit-search-cancel-button { display: none; }
  .query-clear { position: absolute; inset-inline-end: .25rem; inset-block-start: 50%; transform: translateY(-50%); border: 0; background: transparent; padding: .2rem .4rem; }
  .wiki-modes { display: flex; max-inline-size: 100%; }
  .wiki-search :is(input, .wiki-star, .wiki-modes button) { font-size: max(12px, .875rem); line-height: 1.25rem; padding: .5rem .75rem; }
  .wiki-search .wiki-query input { padding-inline-end: 2rem; }
  .wiki-modes button { border-radius: 0; font-family: var(--electron-display); color: var(--muted); }
  .wiki-modes button[aria-pressed=true] { color: light-dark(white,#0a0e17); background: var(--accent); }
  .wiki-modes button:first-child { border-start-start-radius: .4rem; border-end-start-radius: .4rem; }
  .wiki-modes button:last-child { border-start-end-radius: .4rem; border-end-end-radius: .4rem; }
  .wiki-modes button + button { border-inline-start: 0; }
  .wiki-star.saved { color: var(--accent); opacity: 1; }
  .wiki-saved, .wiki-saved ul, .wiki-saved li { display: flex; flex-wrap: wrap; gap: .3rem; align-items: start; }
  .wiki-saved ul { margin: 0; padding: 0; list-style: none; }
  .wiki-saved { align-items: center; }
  .wiki-saved span { text-transform: uppercase; color: var(--muted); font-size: var(--type-small); letter-spacing: .05em; }
  .wiki-saved li { border-radius: .5rem; border: 1px solid var(--border); padding: .25rem .625rem; background: var(--control); max-width: 100%; }
  .wiki-saved li.active { background: var(--nav-selected); color: var(--accent); border-color: var(--accent); }
  .wiki-saved button { border: 0; background: transparent; padding: 0; color: inherit; overflow-wrap: anywhere; font-size: max(12px, .875rem); }
  label { color: var(--muted); }
  input { min-width: 0; inline-size: 100%; }
  .wiki-table { max-block-size: 55vh; font-size: max(12px, .875rem); line-height: 1.25rem; }
  .wiki-table table { min-inline-size: min(100%, 33rem); }
  .wiki-table th, .wiki-table td { padding: .375rem .75rem; overflow-wrap: anywhere; font-weight: 400; }
  .wiki-table tbody tr { border-block-start: 1px solid var(--border); }
  .wiki-table tbody tr:hover { background: var(--control); }
  .wiki-table tbody td:not(:last-child) { color: var(--muted); }
  .wiki-table thead th { color: var(--muted); font-size: var(--type-small); letter-spacing: .04em; text-transform: uppercase; }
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
  .source-kind { display: inline-block; margin-inline-end: .35rem; padding-inline: .25rem; border: 1px solid var(--border); border-radius: .2rem; color: var(--muted); font-size: var(--type-caption); }
  .drop-rarity { display: inline-block; margin-inline-end: .35rem; color: var(--accent); }
  .wiki-details { margin-block: 1rem; padding: 1rem; background: var(--panel); border: 1px solid var(--border); border-radius: .6rem; }
  .spawn-panel { padding: .625rem .75rem; }
  .spawn-heading { display: flex; flex-wrap: wrap; justify-content: start; align-items: baseline; gap: .35rem .65rem; }
  .spawn-heading > span { color: var(--muted); font-size: var(--type-small); letter-spacing: .05em; text-transform: uppercase; }
  .spawn-heading button { font: 600 max(12px, .875rem)/1.25rem var(--electron-display); }
  .detail-title, .detail-title > div { display: flex; flex-wrap: wrap; align-items: start; justify-content: space-between; gap: .45rem; }
</style>
