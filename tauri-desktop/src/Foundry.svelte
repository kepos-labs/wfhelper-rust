<script>
  import { choice, readView, saveView } from './viewPreferences.js';
  import { onMount, untrack } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import RelicImage from './RelicImage.svelte';
  import SegmentedControl from './SegmentedControl.svelte';
  import { foundryDuration } from './foundryDuration.js';
  import { itemNames, localizeRows, localizePlan } from './itemLanguage.js';
  let names;
  let products;
  let { onSources, initialTab = null, catalogRevision } = $props();

  const tabs = ['En cours', 'Recettes', 'Objectifs', 'À récolter'];
  const tabOptions = tabs.map((name) => [name, name]);
  const categories = [
    ['Warframe', 'Warframes'],
    ['Primary', 'Armes principales'],
    ['Secondary', 'Armes secondaires'],
    ['Melee', 'Armes de mêlée'],
    ['Archwing', 'Archwing'],
    ['Companion', 'Compagnons'],
    ['Appearance', 'Apparence'],
    ['Gear', 'Équipement'],
    ['Modular', 'Pièces modulaires'],
    ['Misc', 'Divers ou non classés'],
  ];
  const date = new Intl.DateTimeFormat('fr-FR', { dateStyle: 'short', timeStyle: 'medium' });
  const number = new Intl.NumberFormat('fr-FR');
  const amount = (value) => number.format(BigInt(value));
  const validDate = (value) => Number.isFinite(value) && Math.abs(value) <= 8.64e15;
  const status = (deadline, time) => !validDate(deadline) ? 'Échéance inconnue' :
    deadline <= time ? 'Prête à récupérer' : 'En fabrication';
  const remaining = (deadline, time) => validDate(deadline) && deadline > time
    ? foundryDuration(Math.ceil((deadline - time) / 1000)) : null;
  const saved = readView('foundry');
  const categoryIds = ['', ...categories.map(([id]) => id)];
  let preferredTab = $state(choice(saved.tab, tabs));
  // A dashboard shortcut is a one-off destination, not a change of preference.
  let tab = $state(untrack(() => choice(initialTab, tabs, preferredTab)));
  let data = $state.raw(null);
  let error = $state('');
  let working = $state(false);
  let catalogStatus = $state('');
  let now = $state(Date.now());
  let query = $state('');
  let limit = $state(30);
  let selected = $state(null);
  let recipePlan = $state.raw(null);
  let orderStatus = $state(choice(saved.orderStatus, ['', 'Prête à récupérer', 'En fabrication', 'Échéance inconnue']));
  let recipeStatus = $state(choice(saved.recipeStatus, ['', 'ready', 'buildable-sets', 'owned', 'missing', 'unknown']));
  let orderCategory = $state(choice(saved.orderCategory, categoryIds));
  let recipeCategory = $state(choice(saved.recipeCategory, categoryIds));
  let recipeSort = $state(choice(saved.recipeSort, ['', 'blueprints', 'credits', 'duration']));
  let planMode = $state('direct');
  let missingOnly = $state(saved.missingOnly === true);
  $effect(() => saveView('foundry', {
    tab: preferredTab, orderStatus, orderCategory, recipeStatus, recipeCategory, recipeSort, missingOnly,
  }));
  let loadedBuildableSets = $state(false);
  const normalize = (text) => text.normalize('NFD').replace(/\p{Diacritic}/gu, '').toLowerCase();
  const collator = new Intl.Collator('fr', { numeric: true, sensitivity: 'base' });

  const categoryTabs = [['', 'Toutes'], ...categories];
  // The unfiltered cards and filtered lists must agree on chain availability.
  const needsSets = $derived(tab === 'Recettes');
  const buildable = (recipe) => recipe.ready === true || recipe.buildable_set === true;
  const orders = $derived((data?.orders ?? []).filter((order) =>
    (!orderCategory || (order.category ?? 'Misc') === orderCategory) &&
    (!orderStatus || status(order.deadline, now) === orderStatus))
    .sort((a, b) => (a.deadline ?? Infinity) - (b.deadline ?? Infinity)));
  const results = $derived.by(() => {
    const terms = normalize(query.trim()).split(/\s+/).filter(Boolean);
    return (data?.recipes ?? []).filter((row) => {
      if (recipeCategory && (row.category ?? 'Misc') !== recipeCategory) return false;
      if (recipeStatus === 'ready' && !buildable(row)) return false;
      if (recipeStatus === 'buildable-sets' && row.buildable_set !== true) return false;
      if (recipeStatus === 'owned' && !(row.blueprints && BigInt(row.blueprints) > 0n)) return false;
      if (recipeStatus === 'missing' && (row.ready !== false || buildable(row))) return false;
      if (recipeStatus === 'unknown' && row.ready !== null) return false;
      return terms.every((term) => row.search.includes(term));
    }).sort((a, b) => {
      if (recipeSort === 'blueprints') {
        const left = BigInt(a.blueprints ?? 0);
        const right = BigInt(b.blueprints ?? 0);
        if (left !== right) return left > right ? -1 : 1;
      }
      if (recipeSort === 'credits' || recipeSort === 'duration') {
        const values = recipeSort === 'credits' ? [a.credits, b.credits] : [a.duration_seconds, b.duration_seconds];
        const [leftValue, rightValue] = values;
        if (leftValue === null && rightValue !== null) return 1;
        if (rightValue === null && leftValue !== null) return -1;
        if (leftValue !== null && rightValue !== null) {
          const left = BigInt(leftValue);
          const right = BigInt(rightValue);
          if (left !== right) return left < right ? -1 : 1;
        }
      }
      return collator.compare(a.name, b.name);
    });
  });

  async function update(action, args, watching = false) {
    if (working) return;
    working = true;
    try {
      if (action) await invoke(action, args);
      if (action === 'load_foundry_catalog' || action === 'import_recipes') {
        selected = null;
        recipePlan = null;
      }
      const includeBuildableSets = needsSets;
      const previousRevision = data?.source_revision;
      const snapshot = await invoke('foundry_snapshot', { includeBuildableSets, includeIngredients: includeBuildableSets });
      const [labels, english] = await Promise.all([
        itemNames(invoke), includeBuildableSets ? itemNames(invoke, 'en') : null,
      ]);
      names = labels;
      products = new Map(snapshot.recipes.map(row => [row.id, row.product_id]));
      data = {
        ...snapshot, orders: localizeRows(snapshot.orders, names),
        recipes: localizeRows(snapshot.recipes, names).map(row => {
          const ingredients = localizeRows(row.ingredients, names);
          const ids = row.material_ids ?? ingredients?.map(part => part.id) ?? [];
          const search = normalize([
            row.name, row.originalName, row.id, english?.[row.product_id], ...row.materials,
            ...ids.flatMap(id => [names?.[id], english?.[id]]),
          ].join(' '));
          return { ...row, ingredients, search };
        }),
        goals: localizeRows(snapshot.goals, names, products),
        shopping: localizePlan(snapshot.shopping, names, products),
      };
      loadedBuildableSets = includeBuildableSets;
      if (action === 'load_foundry_catalog' || action === 'import_recipes') catalogStatus = `${number.format(data.recipes.length)} recettes enregistrées pour les prochaines sessions.`;
      if (selected && (!watching || data.source_revision !== previousRevision)) {
        recipePlan = null;
        recipePlan = localizePlan(await invoke('recipe_plan', { id: selected, expand: planMode === 'chain' }), names, products);
      }
      error = '';
    } catch (problem) {
      error = String(problem);
    } finally {
      working = false;
    }
  }

  $effect(() => {
    if (needsSets && !working && !loadedBuildableSets && !error) {
      void update();
    }
  });

  async function inspect(id, expand = false) {
    if (working) return;
    selected = id;
    planMode = expand ? 'chain' : 'direct';
    recipePlan = null;
    working = true;
    try {
      recipePlan = localizePlan(await invoke('recipe_plan', { id, expand }), names, products);
      error = '';
    } catch (problem) {
      error = String(problem);
    } finally {
      working = false;
    }
  }

  async function importCatalog(event) {
    const file = event.currentTarget.files?.[0];
    event.currentTarget.value = '';
    if (!file) return;
    if (file.size > 8 * 1024 * 1024) {
      error = 'Catalogue de recettes supérieur à 8 Mio.';
      return;
    }
    try {
      await update('import_recipes', { json: await file.text() });
    } catch (problem) {
      error = String(problem);
    }
  }

  async function loadPublicCatalog() {
    catalogStatus = 'Chargement du catalogue public…';
    await update('load_foundry_catalog');
    if (error) catalogStatus = '';
  }

  let loadedCatalog = untrack(() => catalogRevision);
  $effect(() => {
    if (loadedCatalog === catalogRevision || working) return;
    loadedCatalog = catalogRevision;
    untrack(() => update());
  });

  onMount(() => {
    update();
    const timer = setInterval(() => { now = Date.now(); }, 1000);
    const refresh = setInterval(() => {
      if (tab === 'En cours' || needsSets) update(undefined, undefined, true);
    }, 10000);
    return () => { clearInterval(timer); clearInterval(refresh); };
  });
</script>

{#snippet requirements(plan)}
  {#if plan.duration}
    {@const known = foundryDuration(plan.duration.seconds)}
    {@const unknown = BigInt(plan.duration.unknown_builds)}
    {#if known && (plan.duration.seconds !== '0' || unknown === 0n)}
      <p>Durée cumulée sans chevauchement · {unknown > 0n ? 'au moins ' : ''}{known}</p>
    {/if}
    {#if unknown > 0n}
      <p>Durée inconnue pour {amount(unknown)} fabrication(s).</p>
    {/if}
    {#if !known}<p>Durée cumulée supérieure à la limite du calcul.</p>{/if}
  {/if}
  <p>{amount(plan.credits)} crédits {BigInt(plan.unknown_credit_builds) > 0n ? 'connus au minimum' : 'nécessaires'}</p>
  {#if BigInt(plan.unknown_credit_builds) > 0n}
    <p>Coût indisponible pour {amount(plan.unknown_credit_builds)} fabrication(s).</p>
  {/if}
  {#if plan.credit_balance !== null}
    <p>Solde · {amount(plan.credit_balance)} crédits
      {#if BigInt(plan.credit_missing) > 0n} · {amount(plan.credit_missing)} crédits manquants{#if BigInt(plan.unknown_credit_builds) > 0n} au minimum{/if}{/if}
    </p>
  {/if}
  {#if plan.subcrafts.length}
    <details>
      <summary>Sous-fabrications</summary>
      <ul>{#each plan.subcrafts as row (row.id)}<li>{row.name} ×{amount(row.count)} · {foundryDuration(row.duration_seconds) ?? 'Durée inconnue'} par fabrication</li>{/each}</ul>
    </details>
  {/if}
  {#if plan.lines.length}
    <label class="inline-option"><input type="checkbox" bind:checked={missingOnly}> Manquants uniquement</label>
    <!-- svelte-ignore a11y_no_noninteractive_tabindex (the overflow region must be keyboard scrollable) -->
    <div class="inventory-table" role="region" aria-label="Matériaux et schémas" tabindex="0">
      <table aria-label="Matériaux et schémas">
        <thead><tr><th scope="col">Objet</th><th scope="col">Type</th><th scope="col">Nécessaire</th><th scope="col">Disponible</th><th scope="col">Manquant</th></tr></thead>
        <tbody>
          {#each plan.lines.filter((line) => !missingOnly || BigInt(line.missing) > 0n) as line}
            <tr><th scope="row"><button type="button" class="material-name" aria-label={line.name + ' · sources de butin'}
              onclick={() => onSources(line)}><RelicImage image={line.image} fallback={line.fallback_image} size={22} />{line.name}</button></th><td>{line.kind}</td><td>{amount(line.needed)}</td><td>{amount(line.owned)}</td><td>{amount(line.missing)}</td></tr>
          {/each}
        </tbody>
      </table>
    </div>
    {#if missingOnly && plan.lines.every((line) => BigInt(line.missing) === 0n)}
      <p role="status">Aucun composant ni schéma manquant.</p>
    {/if}
  {/if}
{/snippet}

<header>
  <div><h1>Fonderie</h1><p>{data?.source ? date.format(data.source * 1000) : 'Inventaire indisponible'}</p></div>
  <button onclick={() => update()} disabled={working}>Actualiser</button>
</header>
<div class="foundry-tabs">
  <SegmentedControl label="Vues de la fonderie" value={tab} options={tabOptions} onChange={(name) => { preferredTab = tab = name; }} />
</div>
{#if error}<p class="notice" role="status">{error}</p>{/if}
{#each data?.warnings ?? [] as warning}<p class="notice">{warning}</p>{/each}

{#if tab === 'En cours'}
  <search class="filters" aria-label="Filtrer les fabrications">
    <label>État<select bind:value={orderStatus}><option value="">Tous</option>
      <option>Prête à récupérer</option><option>En fabrication</option><option>Échéance inconnue</option>
    </select></label>
    <label>Catégorie<select bind:value={orderCategory}>
      <option value="">Toutes</option>
      {#each categories as [category, label]}<option value={category}>{label}</option>{/each}
    </select></label>
  </search>
  {#if data?.source && !orders.length}<p class="empty">Aucune fabrication pour ce filtre.</p>{/if}
  <div class="cards foundry-cards">
    {#each orders as order}
      <article class="foundry-card" data-foundry-state={!validDate(order.deadline) ? 'unknown' : order.deadline <= now ? 'claimable' : 'building'}>
        <div class="item-heading">
          <RelicImage image={order.image} fallback={order.fallback_image} size={56} />
          <div>
            <h2>{order.name}</h2>
            <p class="foundry-state">{status(order.deadline, now)}{#if remaining(order.deadline, now)} · {remaining(order.deadline, now)} restantes{/if}</p>
            {#if validDate(order.deadline)}<p><time datetime={new Date(order.deadline).toISOString()}>{date.format(order.deadline)}</time></p>{/if}
          </div>
        </div>
      </article>
    {/each}
  </div>
{:else if tab === 'Recettes'}
  <search class="filters inventory-filters" aria-label="Filtrer les recettes" onchange={() => { limit = 30; }}>
    <label class="search">Recherche<input type="search" name="recipe" bind:value={query} placeholder="Recette ou matériau" oninput={() => { limit = 30; }}></label>
    <label class="availability">Disponibilité<select bind:value={recipeStatus}><option value="">Toutes</option>
      <option value="ready">Fabricables</option>
      <option value="buildable-sets">Ensembles complets fabricables</option>
      <option value="owned">Schéma disponible</option><option value="missing">Éléments manquants</option><option value="unknown">Stock inconnu</option>
    </select></label>
    <label>Tri<select bind:value={recipeSort}><option value="">Nom</option><option value="blueprints">Schémas disponibles</option><option value="credits">Coût croissant</option><option value="duration">Durée croissante</option></select></label>
    {#if query || recipeStatus || recipeSort || recipeCategory}
      <button type="button" onclick={() => { query = ''; recipeStatus = ''; recipeSort = ''; recipeCategory = ''; limit = 30; }}>Réinitialiser les filtres</button>
    {/if}
  </search>
  <div class="foundry-tabs categories">
    <SegmentedControl label="Catégorie de recette" value={recipeCategory} options={categoryTabs}
      onChange={(category) => { recipeCategory = category; limit = 30; }} />
  </div>
  <div class="catalog-actions">
    <label>Importer un catalogue JSON<input type="file" accept=".json,application/json" onchange={importCatalog} disabled={working}></label>
    <button type="button" disabled={working} onclick={loadPublicCatalog}>Charger le catalogue public</button>
  </div>
  {#if catalogStatus}<p role="status">{catalogStatus}</p>{/if}
  {#if needsSets && !loadedBuildableSets && !error}
    <p role="status">Vérification des ensembles…</p>
  {:else}
    <p role="status">{number.format(results.length)} {results.length === 1 ? 'recette' : 'recettes'}</p>
    {#if !results.length && data?.recipes.length}
      <p class="empty" data-foundry-empty>Aucune recette ne correspond aux filtres.</p>
    {/if}
    <div class="cards foundry-cards">
      {#each results.slice(0, limit) as recipe (recipe.id)}
        <article class="foundry-card" data-foundry-state={buildable(recipe) ? 'ready' : recipe.ready === false ? 'missing' : 'unknown'}>
          <div class="resource-card">
            <div class="item-heading">
              <span class="recipe-icon"><RelicImage image={recipe.image} fallback={recipe.fallback_image} size={56} /></span>
              <div class="recipe-info">
                <div class="recipe-name">
                  <h2><button class="recipe-title" type="button" id={'recipe-' + recipe.id} aria-label={recipe.name} onclick={() => inspect(recipe.id)} disabled={working}
                    aria-expanded={selected === recipe.id && !!recipePlan} title="Composants">{recipe.name}</button></h2>
                  {#if recipe.blueprints !== null}<strong title="Schémas disponibles">×{amount(recipe.blueprints)}</strong>{/if}
                </div>
                <div class="recipe-status">
                  <span class="foundry-state">{buildable(recipe) ? 'Fabricable' : recipe.ready === false ? (recipe.buildable_set === null ? 'Fabrication directe impossible' : 'Éléments manquants') : 'Stock inconnu'}</span>
                  {#if recipe.is_ingredient}
                    <span class="recipe-badge">
                      <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" aria-hidden="true">
                        <path d="M3 4.5h4.5v4.5H3z M8.5 2h4.5v4.5H8.5z M8.5 9h4.5v4.5H8.5z M7.5 6.75h1M10.75 6.5v2.5" />
                      </svg>
                      Utilisé en fabrication
                    </span>
                  {/if}
                </div>
              </div>
            </div>
            {#if recipe.ingredients?.length}
              {@const few = recipe.ingredients.length <= 2}
              <div class="ingredients" class:few>
                {#each recipe.ingredients as part (part.id)}
                  {@const state = part.available == null ? 'unknown' : BigInt(part.available) >= BigInt(part.needed) ? 'owned' : part.blueprint_held ? 'blueprint' : 'missing'}
                  {@const label = state === 'blueprint' ? part.name + ' · Schéma possédé, pièce non fabriquée' : part.name}
                  <label for={'recipe-' + recipe.id} class="ingredient" data-ingredient={part.id} data-part-state={state} title={label}>
                    <span class="part-icon">
                      <RelicImage image={part.image} fallback={part.fallback_image} size={few ? 56 : 40} />
                      <span>{part.name}</span>
                    </span>
                    <span class="quantity">{part.available == null ? '?' : amount(part.available)}/{amount(part.needed)}</span>
                    {#if state !== 'unknown'}
                      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3.5"
                        stroke-linecap="round" stroke-linejoin="round" role="img"
                        aria-label={state === 'owned' ? 'Disponible' : state === 'blueprint' ? 'Schéma possédé' : 'Manquant'}>
                        {#if state === 'owned'}
                          <path d="M5 12.5l4.5 4.5L19 7.5" />
                        {:else if state === 'blueprint'}
                          <circle cx="12" cy="12" r="5" fill="currentColor" stroke="none" />
                        {:else}
                          <path d="M6 6l12 12M18 6L6 18" />
                        {/if}
                      </svg>
                    {/if}
                  </label>
                {/each}
              </div>
            {/if}
            <div class="recipe-cost">
              <strong>{recipe.credits === null ? 'Coût inconnu' : `${amount(recipe.credits)} crédits`}</strong>
              <span>⏱ {foundryDuration(recipe.duration_seconds) ?? 'Durée inconnue'}</span>
              {#if recipe.output !== '1'}<span>Production ×{amount(recipe.output)}</span>{/if}
              {#if recipe.reusable}<span>Réutilisable</span>{/if}
              {#if recipe.owned != null}
                <span class="recipe-badge owned" class:positive={BigInt(recipe.owned) > 0n}>
                  <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" aria-hidden="true">
                    <path d="M2 5.5 8 2l6 3.5v5L8 14l-6-3.5z M2 5.5 8 9l6-3.5 M8 9v5" />
                  </svg>
                  {amount(recipe.owned)} possédé{BigInt(recipe.owned) > 1n ? 's' : ''}
                </span>
              {/if}
            </div>
          </div>
          <div class="recipe-actions">
            <button type="button" onclick={() => inspect(recipe.id, true)} disabled={working}>Vérifier la chaîne</button>
            <button type="button" onclick={() => update('change_goal', { id: recipe.id, add: true })} disabled={working}>Ajouter aux objectifs</button>
          </div>
          {#if selected === recipe.id && recipePlan}
            {#if planMode === 'chain'}
              <p class="chain-status" role="status">
                <strong>{recipePlan.availability === 'available' ? 'Fabricable avec ton stock'
                  : recipePlan.availability === 'missing' ? 'Il manque des éléments pour cette chaîne'
                  : 'Crédits à confirmer pour cette chaîne'}</strong>
              </p>
              {#if recipePlan.availability === 'missing'}
                <p>Les quantités ci-dessous correspondent aux sous-recettes retenues pour ce calcul.</p>
              {/if}
            {/if}
            {@render requirements(recipePlan)}
          {/if}
        </article>
      {/each}
    </div>
    {#if limit < results.length}<button class="more" onclick={() => { limit += 30; }}>Afficher 30 de plus</button>{/if}
  {/if}
{:else if tab === 'Objectifs'}
  {#if !data?.goals.length}<p class="empty">Aucun objectif enregistré.</p>{/if}
  <div class="cards">
    {#each data?.goals ?? [] as goal (goal.id)}
      <article>
        <h2>{goal.name}</h2><p>{amount(goal.count)} à fabriquer</p>
        <button onclick={() => update('change_goal', { id: goal.id, add: false })} disabled={working}>Retirer une fabrication</button>
        <button onclick={() => update('change_goal', { id: goal.id, add: true })} disabled={working}>Ajouter une fabrication</button>
      </article>
    {/each}
  </div>
{:else if data?.shopping}
  {@render requirements(data.shopping)}
{:else}
  <p class="empty">Ajoute un objectif pour calculer les composants et les matériaux manquants.</p>
{/if}

<style>
  .foundry-tabs { border-block-end: 1px solid var(--border); margin-block: .85rem .65rem; }
  .foundry-tabs :global(.eras) { margin: 0; gap: .25rem; }
  .foundry-tabs :global(.eras > button) {
    border: 0;
    border-block-end: 2px solid transparent;
    border-radius: 0;
    background: transparent;
    color: var(--muted);
  }
  .foundry-tabs :global(.eras > button[aria-pressed=true]) {
    border-block-end-color: var(--accent);
    color: var(--accent);
  }
  .foundry-cards { grid-template-columns: repeat(auto-fill, minmax(min(100%, 380px), 1fr)); gap: .75rem; }
  .foundry-cards .foundry-card { padding: .625rem .75rem; border-radius: .55rem; }
  .foundry-card[data-foundry-state="claimable"] { --state-color: var(--accent); }
  .foundry-card[data-foundry-state="building"] { --state-color: var(--electron-blue, var(--accent)); }
  .foundry-card[data-foundry-state="ready"] { --state-color: var(--success); }
  .foundry-cards .foundry-card[data-foundry-state] { border-color: color-mix(in srgb, var(--state-color, var(--border)) 55%, var(--border)); }
  .foundry-state { color: var(--state-color, var(--muted)); font: 700 var(--type-small) var(--electron-display, system-ui); letter-spacing: .035em; text-transform: uppercase; }
  .foundry-card h2 { margin: 0; font-size: 1.05rem; overflow-wrap: anywhere; }
  .recipe-title { padding: 0; border: 0; background: transparent; color: inherit; text-align: start; font: inherit; }
  .inventory-filters { display: flex; flex-wrap: wrap; align-items: end; }
  .inventory-filters label { flex: 1 1 9rem; min-width: 0; }
  .inventory-filters .availability { flex-basis: 15rem; }
  .inventory-filters .search { flex-grow: 2; }
  .categories :global(.eras > button) { padding: .35rem .5rem; font: 600 max(12px, .9rem) var(--electron-display, system-ui); }
  .resource-card { position: relative; display: grid; gap: .5rem; }
  .resource-card .item-heading { gap: .75rem; min-width: 0; }
  .recipe-icon { flex: 0 0 56px; height: 56px; }
  .recipe-info { display: grid; min-width: 0; gap: .25rem; }
  .recipe-name, .recipe-cost { display: flex; align-items: center; gap: .5rem; min-width: 0; }
  .recipe-name h2, .recipe-cost { font: 600 max(12px, .875rem) var(--electron-display, system-ui); }
  .recipe-name h2 { min-width: 0; }
  .recipe-title { display: block; max-width: 100%; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .recipe-title::after { content: ''; position: absolute; inset: 0; }
  .ingredients { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: .375rem 1rem; padding-left: .25rem; }
  .ingredient { position: relative; display: flex; align-items: center; gap: .5rem; color: var(--muted); cursor: pointer; }
  .few .ingredient { font-size: 1.125rem; }
  .part-icon { display: flex; align-items: center; min-width: 0; height: 40px; }
  .few .part-icon { height: 56px; }
  .part-icon :global(img) { max-width: 100%; }
  .part-icon span { font-size: var(--type-small); }
  .part-icon:has(:global(img)) span { position: absolute; width: 1px; clip-path: inset(50%); }
  .quantity { flex-shrink: 0; max-width: 55%; }
  .part-icon span, .quantity { overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .ingredient svg { flex: none; width: 1rem; color: var(--electron-danger, #c44); }
  .few .ingredient svg { width: 1.25rem; }
  [data-part-state="owned"] svg { color: var(--success); }
  [data-part-state="blueprint"] svg { color: var(--warning); }
  .resource-card .foundry-state { font-size: var(--type-small); letter-spacing: .05em; }
  .recipe-status { display: flex; gap: .5rem; align-items: center; flex-wrap: wrap; }
  .recipe-badge {
    display: inline-flex; align-items: center; gap: .25rem; padding: .125rem .5rem;
    color: var(--muted); background: var(--control); border: 1px solid var(--border); border-radius: 999px;
    font: 700 var(--type-small)/1rem var(--electron-display, system-ui); letter-spacing: .08em; text-transform: uppercase;
  }
  .recipe-badge svg { width: .875rem; }
  .recipe-badge.owned { margin-inline-start: auto; }
  .recipe-badge.positive { color: var(--success); background: color-mix(in srgb, currentColor 10%, transparent); border-color: color-mix(in srgb, currentColor 30%, transparent); }
  .recipe-cost { border-top: 1px solid var(--border); padding-top: .5rem; gap: .75rem; flex-wrap: wrap; }
  .resource-card strong { color: var(--accent); }
  .foundry-cards .foundry-card:has(.resource-card:hover .recipe-title:enabled) { background: var(--control); }
  .recipe-actions { display: flex; flex-wrap: wrap; gap: .35rem; margin-block-start: .45rem; }
  .recipe-actions button { padding: .25rem .45rem; }
  .catalog-actions { display: flex; flex-wrap: wrap; align-items: end; gap: .55rem 1rem; margin-block-start: .8rem; }
  .catalog-actions label { display: grid; gap: .25rem; }
  .chain-status { color: var(--accent); margin-block-start: .65rem; }
  .inline-option { display: inline-flex; gap: .45rem; align-items: center; margin-block: .5rem; }
  .item-heading, .material-name { display: flex; align-items: center; gap: .65rem; }
  .item-heading :global(img), .material-name :global(img) { flex-shrink: 0; }
</style>
