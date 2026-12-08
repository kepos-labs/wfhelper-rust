<script>
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import RelicImage from './RelicImage.svelte';
  import SegmentedControl from './SegmentedControl.svelte';
  import { foundryDuration } from './foundryDuration.js';
  let { onSources, initialTab = null } = $props();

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
  let tab = $state(tabs[0]);
  let data = $state.raw(null);
  let error = $state('');
  let working = $state(false);
  let catalogStatus = $state('');
  let now = $state(Date.now());
  let query = $state('');
  let limit = $state(30);
  let selected = $state(null);
  let recipePlan = $state.raw(null);
  let orderStatus = $state('');
  let recipeStatus = $state('');
  let orderCategory = $state('');
  let recipeCategory = $state('');
  let recipeSort = $state('');
  let planMode = $state('direct');
  let missingOnly = $state(false);
  let loadedBuildableSets = $state(false);
  const normalize = (text) => text.normalize('NFD').replace(/\p{Diacritic}/gu, '').toLowerCase();
  const collator = new Intl.Collator('fr', { numeric: true, sensitivity: 'base' });

  const orders = $derived((data?.orders ?? []).filter((order) =>
    (!orderCategory || (order.category ?? 'Misc') === orderCategory) &&
    (!orderStatus || status(order.deadline, now) === orderStatus))
    .sort((a, b) => (a.deadline ?? Infinity) - (b.deadline ?? Infinity)));
  const results = $derived.by(() => {
    const terms = normalize(query.trim()).split(/\s+/).filter(Boolean);
    return (data?.recipes ?? []).filter((row) => {
      if (recipeCategory && (row.category ?? 'Misc') !== recipeCategory) return false;
      if (recipeStatus === 'ready' && row.ready !== true) return false;
      if (recipeStatus === 'buildable-sets' && row.buildable_set !== true) return false;
      if (recipeStatus === 'owned' && !(row.blueprints && BigInt(row.blueprints) > 0n)) return false;
      if (recipeStatus === 'missing' && row.ready !== false) return false;
      if (recipeStatus === 'unknown' && row.ready !== null) return false;
      const search = normalize([row.name, row.id, ...row.materials].join(' '));
      return terms.every((term) => search.includes(term));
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
      const includeBuildableSets = recipeStatus === 'buildable-sets';
      const previousRevision = data?.source_revision;
      data = await invoke('foundry_snapshot', { includeBuildableSets });
      loadedBuildableSets = includeBuildableSets;
      if (action === 'load_foundry_catalog' || action === 'import_recipes') catalogStatus = `${number.format(data.recipes.length)} recettes enregistrées pour les prochaines sessions.`;
      if (selected && (!watching || data.source_revision !== previousRevision)) {
        recipePlan = null;
        recipePlan = await invoke('recipe_plan', { id: selected, expand: planMode === 'chain' });
      }
      error = '';
    } catch (problem) {
      error = String(problem);
    } finally {
      working = false;
    }
  }

  $effect(() => {
    if (tab === 'Recettes' && recipeStatus === 'buildable-sets' && !working && !loadedBuildableSets && !error) {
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
      recipePlan = await invoke('recipe_plan', { id, expand });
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

  onMount(() => {
    if (tabs.includes(initialTab)) tab = initialTab;
    update();
    const timer = setInterval(() => { now = Date.now(); }, 1000);
    const refresh = setInterval(() => {
      if (tab === 'En cours' || (tab === 'Recettes' && recipeStatus === 'buildable-sets')) update(undefined, undefined, true);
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
  <SegmentedControl label="Vues de la fonderie" value={tab} options={tabOptions} onChange={(name) => { tab = name; }} />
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
    <label>Disponibilité<select bind:value={recipeStatus}><option value="">Toutes</option>
      <option value="ready">Fabricables directement</option>
      <option value="buildable-sets">Ensembles complets fabricables</option>
      <option value="owned">Schéma disponible</option><option value="missing">Éléments manquants</option><option value="unknown">Stock inconnu</option>
    </select></label>
    <label>Catégorie<select bind:value={recipeCategory}>
      <option value="">Toutes</option>
      {#each categories as [category, label]}<option value={category}>{label}</option>{/each}
    </select></label>
    <label>Tri<select bind:value={recipeSort}><option value="">Nom</option><option value="blueprints">Schémas disponibles</option><option value="credits">Coût croissant</option><option value="duration">Durée croissante</option></select></label>
    {#if query || recipeStatus || recipeSort || recipeCategory}
      <button type="button" onclick={() => { query = ''; recipeStatus = ''; recipeSort = ''; recipeCategory = ''; limit = 30; }}>Réinitialiser les filtres</button>
    {/if}
  </search>
  <div class="catalog-actions">
    <label>Importer un catalogue JSON<input type="file" accept=".json,application/json" onchange={importCatalog} disabled={working}></label>
    <button type="button" disabled={working} onclick={loadPublicCatalog}>Charger le catalogue public</button>
  </div>
  <p role="status">{catalogStatus}</p>
  <p role="status">{number.format(results.length)} recettes</p>
  <div class="cards foundry-cards">
    {#each results.slice(0, limit) as recipe (recipe.id)}
      <article class="foundry-card" data-foundry-state={recipe.ready === true ? 'ready' : recipe.ready === false ? 'missing' : 'unknown'}>
        <div class="item-heading">
          <RelicImage image={recipe.image} fallback={recipe.fallback_image} size={56} />
          <div>
            <h2><button class="recipe-title" type="button" onclick={() => inspect(recipe.id)} disabled={working}>{recipe.name}</button></h2>
            <p class="foundry-state">{recipe.ready === true ? 'Fabricable directement' : recipe.ready === false ? 'Composants ou schémas à prévoir' : 'Stock inconnu'}</p>
            {#if recipe.blueprints !== null}
              <p>Schémas disponibles · {amount(recipe.blueprints)}{recipe.reusable ? ' · Réutilisable' : ''}</p>
            {/if}
          </div>
        </div>
        <p>Production ×{amount(recipe.output)} · {recipe.credits === null ? 'Coût inconnu' : `${amount(recipe.credits)} crédits`} · {foundryDuration(recipe.duration_seconds) ?? 'Durée inconnue'}</p>
        <div class="recipe-actions">
          <button type="button" onclick={() => inspect(recipe.id)} disabled={working}>Composants</button>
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
  .foundry-state { color: var(--state-color, var(--muted)); font: 700 .85rem var(--electron-display, system-ui); letter-spacing: .035em; text-transform: uppercase; }
  .foundry-card h2 { margin: 0; font-size: 1.05rem; overflow-wrap: anywhere; }
  .recipe-title { padding: 0; border: 0; background: transparent; color: inherit; text-align: start; font: inherit; }
  .recipe-title:hover { text-decoration: underline; }
  .recipe-actions { display: flex; flex-wrap: wrap; gap: .35rem; margin-block-start: .45rem; }
  .recipe-actions button { padding: .25rem .45rem; }
  .catalog-actions { display: flex; flex-wrap: wrap; align-items: end; gap: .55rem 1rem; margin-block-start: .8rem; }
  .catalog-actions label { display: grid; gap: .25rem; }
  .chain-status { color: var(--accent); margin-block-start: .65rem; }
  .inline-option { display: inline-flex; gap: .45rem; align-items: center; margin-block: .5rem; }
  .item-heading, .material-name { display: flex; align-items: center; gap: .65rem; }
  .item-heading :global(img), .material-name :global(img) { flex-shrink: 0; }
</style>
