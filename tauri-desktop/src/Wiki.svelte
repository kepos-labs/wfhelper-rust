<script>
  import { invoke } from '@tauri-apps/api/core';
  import { onMount } from 'svelte';
  let { onItem, initialQuery = null } = $props();

  const modes = [['item', 'Objet'], ['place', 'Lieu'], ['enemy', 'Ennemi']];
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
      void search({ query, mode, exact: true, itemId: initialQuery.id, bounty: initialQuery.bounty }, 0, false, true, initialQuery.refinement);
    }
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
    if (busy || !text.trim()) return;
    query = text;
    openError = '';
    search({ query: text.trim(), mode }).then((ok) => { if (ok) history = []; });
  }

  async function search(criteria, page = 0, reload = false, focusDetail = false, preferredRefinement = 'Intact') {
    if (busy || !criteria.query.trim()) return false;
    busy = true;
    error = '';
    try {
      data = await invoke('wiki_search', {
        query: criteria.query, mode: criteria.mode, itemId: criteria.itemId, exact: criteria.exact ?? false, page, reload,
      });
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
      error = String(reason);
      return false;
    } finally { busy = false; }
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

<header>
  <div><h1>Wiki</h1><p>Tables de butin · WFCD</p></div>
  <button disabled={busy || !submitted} onclick={() => search(submitted, data.page, true)}>Actualiser les tables</button>
</header>

<search aria-label="Recherche dans les tables de butin">
  <form class="wiki-search" onsubmit={(event) => {
    event.preventDefault();
    runSearch(query);
  }}>
    <div>
      <label for="wiki-mode">Rechercher par</label>
      <select id="wiki-mode" name="mode" bind:value={mode} disabled={busy}>
        {#each modes as [key, label] (key)}<option value={key}>{label}</option>{/each}
      </select>
    </div>
    <div><label for="wiki-query">Nom</label><input id="wiki-query" name="query" type="search" bind:value={query} maxlength="120" required /></div>
    <button type="submit" disabled={busy}>Rechercher</button>
  </form>
  <div class="wiki-saved">
    <button type="button" disabled={!query.trim() || isSaved} onclick={() => saveSearches([...saved[mode], query.trim()])}>
      {isSaved ? 'Recherche enregistrée' : 'Enregistrer la recherche'}
    </button>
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

{#if busy}<p role="status">Recherche dans les tables de butin…</p>{/if}
{#if error}<p class="notice" role="alert">{data ? 'Résultats précédents conservés · ' : ''}{error}</p>{/if}
{#if data}
  {#if data.spawn_nodes?.length}
    <details class="wiki-details" open>
      <summary>Lieux d’apparition · {data.enemy?.name ?? submitted.query}</summary>
      <div class="inventory-table wiki-table">
        <table>
          <caption class="sr-only">Nœuds du Réseau stellaire référencés pour cet ennemi</caption>
          <thead><tr><th scope="col">Planète</th><th scope="col">Nœud</th><th scope="col">Mission</th><th scope="col">Niveaux</th></tr></thead>
          <tbody>
            {#each (allSpawnNodes ? data.spawn_nodes : data.spawn_nodes.slice(0, 12)) as row (row.id)}
              <tr><td>{row.planet}</td><th scope="row">{row.node}</th>
                <td>{row.mission}{row.darkSector ? ' · Secteur obscur' : ''}</td>
                <td>{row.minLevel}–{row.maxLevel}</td></tr>
            {/each}
          </tbody>
        </table>
      </div>
      {#if data.spawn_nodes.length > 12}
        <button type="button" aria-expanded={allSpawnNodes} onclick={() => { allSpawnNodes = !allSpawnNodes; }}>
          {allSpawnNodes ? 'Réduire la liste' : 'Afficher les ' + data.spawn_nodes.length + ' nœuds'}
        </button>
      {/if}
    </details>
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
  {/if}
  {#if !data.relic && data.rows.length}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex (Scrollable results need a keyboard focus target.) -->
    <div class="inventory-table wiki-table" bind:this={table} tabindex="0" role="region" aria-labelledby="wiki-results">
      <table>
        <thead><tr><th scope="col">Récompense</th><th scope="col">Source</th><th scope="col">Type</th><th scope="col">Rareté</th><th scope="col">Chance ou coût</th></tr></thead>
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
              <td>{row.kind}{row.mode ? ' · ' + row.mode : ''}</td><td>{row.rarity ?? '—'}</td>
              <td>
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

<style>
  .wiki-search { display: grid; grid-template-columns: auto minmax(0, 1fr) max-content; gap: .3rem .6rem; align-items: end; margin-block: 1.15rem; }
  .wiki-search > div { display: grid; gap: .3rem; min-width: 0; }
  .wiki-saved, .wiki-saved ul, .wiki-saved li { display: flex; flex-wrap: wrap; gap: .3rem; align-items: start; }
  .wiki-saved ul { margin: 0; padding: 0; list-style: none; }
  label { color: var(--muted); }
  input { min-width: 0; inline-size: 100%; }
  .wiki-table { max-block-size: 55vh; }
  .wiki-table table { min-inline-size: 33rem; }
  .wiki-relic-controls { display: flex; flex-wrap: wrap; gap: .6rem; align-items: end; margin-block: .6rem; }
  .wiki-relic-controls label { display: grid; gap: .25rem; }
  .relic-rewards table { min-inline-size: 0; }
  .relic-rewards thead { position: sticky; inset-block-start: 0; z-index: 1; background: var(--panel); }
  tbody th { position: sticky; inset-inline-start: 0; background: var(--panel); }
  td:last-child { white-space: nowrap; }
  .wiki-link { border: 0; background: transparent; padding: 0; color: var(--accent); text-align: start; text-decoration: underline; text-underline-offset: .15em; }
  .wiki-source { display: block; margin-block-start: .2rem; }
  .wiki-details { margin-block: 1rem; padding: 1rem; background: var(--panel); border: 1px solid var(--border); border-radius: .6rem; }
  .detail-title, .detail-title > div { display: flex; flex-wrap: wrap; align-items: start; justify-content: space-between; gap: .45rem; }
  details { margin-block-start: .65rem; }
  summary { cursor: pointer; }
  @media (max-width: 620px) {
    .wiki-search { grid-template-columns: minmax(0, 1fr); align-items: start; }
  }
</style>
