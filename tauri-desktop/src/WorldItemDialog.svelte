<script>
  import { onMount, tick } from 'svelte';
  import { dialogBackdrop } from './dialogBackdrop.js';
  import { sourceRelic } from './relicSource.js';
  import { relicIcons } from './relicIcons.js';
  import { sortRelicRewards } from './relicSort.js';
  import { invoke } from '@tauri-apps/api/core';
  import { localizeRows } from './itemLanguage.js';
  import RelicImage from './RelicImage.svelte';
  import RelicDetail from './RelicDetail.svelte';
  import { mergeQuotes, readQuotes, scheduleExpiry } from './relicPrices.js';

  let { item: original, onEquipment, onSources, onClose, lookupLoadedRelic, detailRevision,
    names = null, itemActions, itemDetails, tradeSet = null } = $props();
  let path = $state.raw([]);
  const item = $derived(path.at(-1)?.parent ?? original);
  const parent = $derived(equipment?.parent && equipment.parent.id !== original.id &&
    !path.some(step => step.parent.id === equipment.parent.id) ? equipment.parent : null);
  let expanded = $state.raw(null);
  let preview = $state.raw(null);
  let previewError = $state('');
  let detailButton = $state.raw(null);
  let sourceButton;
  let metadata = $state.raw({});
  let request = 0;
  let quoteRequest = 0;
  let pendingPreview = null;

  async function toggleSource(row, counts, planner, button) {
    const current = ++request;
    if (expanded === row) {
      expanded = null;
      return;
    }
    expanded = row;
    sourceButton = button;
    pendingPreview = null;
    preview = null;
    previewError = '';
    // Display the wiki immediately. Fetch the exact projection only on expansion.
    const lookup = planner?.vaulted != null && planner.variants?.some(v => v?.rewards?.length)
      ? Promise.resolve(planner)
      : invoke('world_relic_detail', { id: row.place_query }).catch(() => null);
    let tables;
    function present(info) {
      if (current !== request || expanded !== row) return;
      const result = sourceRelic(row.place_query, tables ?? {}, counts, info);
      if (!result.variants.some(Boolean)) return;
      // Do not change the selected reward or grade underneath an open dialog.
      if (detailButton) pendingPreview = result;
      else preview = result;
      previewError = '';
    }
    let info = planner;
    void lookup.then(value => {
      if (!value || current !== request || expanded !== row) return;
      info = value;
      metadata = { ...metadata, [row.place_query]: value };
      present(value);
    });
    try {
      const result = await invoke('wiki_search', {
        query: row.place_query, mode: 'place', exact: true, page: 0, reload: false,
      });
      tables = result?.relic;
      present(info);
      if (!preview) await lookup;
      if (current === request && expanded === row && !preview) previewError = 'Aucune récompense connue pour cette relique.';
    } catch {
      await lookup;
      if (current === request && expanded === row && !preview) previewError = 'Récompenses indisponibles. Ferme et rouvre la source pour réessayer.';
    }
  }

  async function closeDetail() {
    const button = detailButton;
    quoteRequest++;
    relicQuoteBusy = false;
    detailButton = null;
    if (pendingPreview) preview = pendingPreview;
    pendingPreview = null;
    await tick();
    button?.focus({ preventScroll: true });
  }
  let dialog = $state();
  let equipment = $state.raw(null);
  let description = $state('');
  let recipes = $state.raw([]);
  const activeSet = $derived(!path.length && tradeSet?.id === item.id ? tradeSet : null);
  const groups = $derived.by(() => {
    if (!activeSet) return recipes;
    const ingredients = recipes.flatMap(recipe => recipe.materials);
    const materials = activeSet.parts.map(part => ({
      ...ingredients.find(row => row.id === part.id), ...part, available: part.owned, needed: part.required,
    }));
    const distinct = recipes.filter(recipe => recipe.materials.length !== materials.length ||
      recipe.materials.some(row => !materials.some(part =>
        part.id === row.id && part.needed === row.needed && part.available === row.available)));
    return [{ blueprint: null, materials }, ...distinct];
  });
  let market = $state.raw(null);
  let relic = $state.raw(null);
  function unknownStock(previous) {
    return previous && { ...previous, stock_known: false, counts: [0, 0, 0, 0], other: 0 };
  }
  let relicLoading = $state(false);
  let relicQuote = $state.raw({});
  let quoteClock = $state(Date.now());
  $effect(() => scheduleExpiry(relicQuote, now => { quoteClock = now; }));
  function quoteFor(_, drops) {
    const ids = [...new Set(drops.map(reward => reward.item_id).filter(Boolean))];
    return readQuotes(relicQuote, ids, quoteClock);
  }
  let relicQuoteBusy = $state(false);
  let relicQuoteIssue = $state('');
  let selection = $state.raw(null);
  const selectedMaterial = $derived(selection
    ? groups.find(recipe => recipe.blueprint === selection.blueprint)
      ?.materials.find(material => material.id === selection.id)
    : null);
  let componentQuote = $state.raw(null);
  let componentStatus = $state('');
  let componentSources = $state.raw(null);
  let sourceError = $state(false);
  let showAllSources = $state(false);
  let componentTrigger;
  let tree = $state.raw(null);
  let treeOpen = $state(false);
  let treeStatus = $state('');
  let baroStatus = $state('Recherche dans l’historique…');
  let recipeStatus = $state('Chargement des composants…');
  let marketStatus = $state('Recherche d’une cotation…');
  const format = new Intl.NumberFormat('fr-FR');
  const date = new Intl.DateTimeFormat('fr-FR', { dateStyle: 'medium' });
  const dateTime = new Intl.DateTimeFormat('fr-FR', { dateStyle: 'short', timeStyle: 'short' });
  const itemId = $derived(item.id);
  const canonical = $derived(hasGameRef(itemId));
  const grades = ['Intacte', 'Exceptionnelle', 'Impeccable', 'Éclatante'];
  const gradeShort = ['Int', 'Exc', 'Imp', 'Écl'];
  const ownedRelicSources = $derived(Object.entries(equipment?.relic_stock ?? {})
    .filter(([, counts]) => counts.some(count => count > 0))
    .map(([name]) => name));
  const rarityNames = { Common: 'Commune', Uncommon: 'Peu commune', Rare: 'Rare', Legendary: 'Légendaire' };
  const relicId = $derived(canonical && /\/Lotus\/(?:Relics\/|Types\/Game\/Projections\/)/u.test(item.id));
  const relicGrade = $derived(
    /(?:Silver|Exceptional)$/u.test(item.id ?? '') ? 1 :
      /(?:Gold|Flawless)$/u.test(item.id ?? '') ? 2 :
        /(?:Platinum|Radiant)$/u.test(item.id ?? '') ? 3 : 0
  );

  let trigger;
  onMount(() => {
    trigger = document.activeElement;
    dialog.showModal();
    dialog.querySelector('.close')?.focus();
  });

  $effect(() => {
    let active = true;
    if (relicId) {
      // Re-read stock in place. Keeping the dialog mounted preserves grade and focus.
      void detailRevision;
      relicLoading = true;
      void invoke('world_relic_detail', { id: item.id }).then(value => {
        if (active) relic = value ?? unknownStock(relic);
      }).catch(() => {
        if (active) relic = unknownStock(relic);
      }).finally(() => { if (active) relicLoading = false; });
      return () => { active = false; };
    }
    if (!canonical) {
      recipeStatus = 'Composants indisponibles pour cet objet.';
      marketStatus = 'Cotation indisponible pour cet objet.';
      baroStatus = 'Historique indisponible pour cet objet.';
      return;
    }
    const id = itemId;
    void detailRevision;
    void invoke('world_item_detail', { id, includeRelicStock: true }).then(detail => {
      if (!active) return;
      equipment = detail;
      description = detail?.description ?? '';
      recipes = detail?.recipes ?? [];
      for (const recipe of recipes) {
        recipe.materials = localizeRows(recipe.materials, names);
        recipe.blueprint_name = names?.[recipe.blueprint] ?? recipe.blueprint_name;
      }
      recipeStatus = recipes.length ? '' : detail?.recipes == null && detail
        ? 'Catalogue de recettes indisponible.' : 'Aucune recette disponible pour cet objet.';
    }).catch(() => {
      if (!active) return;
      equipment = null;
      recipes = [];
      recipeStatus = 'Impossible de charger les composants.';
    });
    return () => { active = false; };
  });

  $effect(() => {
    if (relicId || !canonical) return;
    const id = itemId;
    let active = true;
    void invoke('world_market_price', { gameRef: id }).then(quote => {
      if (!active) return;
      market = quote;
      marketStatus = !quote ? 'Aucune correspondance dans le catalogue du marché.'
        : quote.average == null ? 'Aucune cotation disponible dans le relevé.' : '';
    }).catch(() => { if (active) marketStatus = 'Cotation indisponible.'; });
    void invoke('baro_catalog', { reload: false }).then(result => {
      if (!active) return;
      const offered = result.history?.rows?.find(row => row.id === id);
      baroStatus = Number.isFinite(offered?.lastSeen) ? `Dernière apparition le ${date.format(offered.lastSeen)}`
        : result.history ? 'Aucune apparition enregistrée' : 'Historique indisponible';
    }).catch(() => { if (active) baroStatus = 'Historique indisponible'; });
    return () => { active = false; };
  });

  function hasGameRef(id) {
    return typeof id === 'string' && id.startsWith('/Lotus/');
  }

  $effect(() => {
    const material = selectedMaterial;
    if (!hasGameRef(material?.id)) return;
    let active = true;
    void invoke('wiki_search', {
      query: material.name, itemId: material.id, mode: 'item', exact: true, component: true, page: 0, reload: false, ownedRelicSources,
    }).then(result => {
      if (active && selectedMaterial === material) componentSources = result;
    }).catch(() => {
      if (active && selectedMaterial === material) sourceError = true;
    });
    void invoke('world_market_price', { gameRef: material.id, component: true }).then(quote => {
      if (!active || selectedMaterial !== material) return;
      componentQuote = quote;
      componentStatus = quote?.average == null ? 'Aucune cotation disponible.' : '';
    }).catch(() => {
      if (active && selectedMaterial === material) componentStatus = 'Cotation indisponible.';
    });
    return () => { active = false; };
  });

  function selectMaterial(recipe, material, event) {
    if (selectedMaterial === material) {
      closeMaterial();
      return;
    }
    componentTrigger = event.currentTarget;
    expanded = null;
    componentSources = null;
    sourceError = false;
    showAllSources = false;
    componentQuote = null;
    componentStatus = hasGameRef(material.id) ? 'Recherche d’une cotation…' : 'Cotation indisponible.';
    selection = { blueprint: recipe.blueprint, id: material.id };
  }

  function closeMaterial() {
    expanded = null;
    selection = null;
    const button = componentTrigger;
    componentTrigger = null;
    if (button?.isConnected) button.focus({ preventScroll: true });
  }

  function cancelDialog(event) {
    if (!selectedMaterial) return;
    event.preventDefault();
    if (expanded) {
      expanded = null;
      sourceButton?.focus();
      return;
    }
    closeMaterial();
  }

  async function openComponentMarket() {
    const material = selectedMaterial;
    try { await invoke('market_open_item', { slug: componentQuote.slug }); }
    catch {
      if (selectedMaterial === material) componentStatus = 'Impossible d’ouvrir warframe.market pour ce composant.';
    }
  }

  function quantity(value) {
    return value == null ? '—' : format.format(BigInt(value));
  }

  function navigate(action, target = item) {
    dialog.close();
    action(target);
  }

  function close() {
    onClose();
    trigger?.focus({ preventScroll: true });
  }

  async function changeProduct(back) {
    const previous = back ? path.at(-1) : null;
    if (!back && !parent) return;
    const next = back ? path.slice(0, -1) : [...path, { parent, treeOpen }];
    equipment = market = selection = expanded = null;
    recipes = [];
    description = '';
    baroStatus = 'Recherche dans l’historique…';
    recipeStatus = 'Chargement des composants…';
    marketStatus = 'Recherche d’une cotation…';
    treeOpen = previous?.treeOpen ?? false;
    path = next;
    await tick();
    if (dialog?.open) {
      dialog.scrollTop = 0;
      dialog.querySelector(back ? '.close' : '.back')?.focus({ preventScroll: true });
    }
  }

  $effect(() => {
    if (!treeOpen) return;
    void detailRevision;
    let active = true;
    tree = null;
    treeStatus = 'Chargement de l’arbre…';
    void invoke('item_recipe_tree', { itemId, quantity: '1' }).then(result => {
      if (!active) return;
      tree = result;
      treeStatus = result?.root?.children?.length ? '' : 'Aucune sous-recette disponible.';
    }).catch(() => { if (active) treeStatus = 'Impossible de charger l’arbre.'; });
    return () => { active = false; };
  });

  async function openMarket() {
    const owner = path;
    try { await invoke('market_open_item', { slug: market.slug }); }
    catch { if (path === owner) marketStatus = 'Impossible d’ouvrir warframe.market pour cet objet.'; }
  }

  async function loadRelicQuotes(drops) {
    if (relicQuoteBusy) return;
    const owner = ++quoteRequest;
    const ids = [...new Set(drops.map(reward => reward.item_id).filter(Boolean))];
    relicQuoteBusy = true;
    relicQuoteIssue = '';
    try {
      const started = Date.now();
      const quote = await invoke('relic_quotes', { ids });
      if (owner !== quoteRequest) return;
      relicQuote = mergeQuotes(relicQuote, quote, started);
      relicQuoteIssue = quote.warning ?? '';
    } catch { if (owner === quoteRequest) relicQuoteIssue = 'Cotation indisponible.'; }
    finally { if (owner === quoteRequest) relicQuoteBusy = false; }
  }

  function openRewardMarket(reward) {
    void invoke('market_open_item', { gameRef: reward.id }).catch(() => {});
  }
</script>

{#snippet stockBadges(counts)}
  {#each grades as grade, index}
    {#if counts?.[index] > 0}
      <small class="relic-stock" title={grade} aria-label={grade + ' × ' + format.format(counts[index])}>
        {gradeShort[index]} {format.format(counts[index])}
      </small>
    {/if}
  {/each}
{/snippet}

{#snippet recipeBranch(node)}
  <li>
    <span>{node.name} · {quantity(node.needed)}</span>
    {#if node.children?.length}
      <ul>{#each node.children as child}{@render recipeBranch(child)}{/each}</ul>
    {/if}
  </li>
{/snippet}

{#if relic}
  <RelicDetail {relic} stockKnown={relic.stock_known === true} initialGrade={relicGrade} initialSquad={1} {grades}
    {quoteFor} quoteBusy={relicQuoteBusy} quoteIssue={relicQuoteIssue}
    onLoadQuotes={loadRelicQuotes} onMarket={openRewardMarket}
    {onSources} onClose={close} />
{:else}
<dialog use:dialogBackdrop bind:this={dialog} onclose={close} oncancel={cancelDialog}
  onkeydown={event => { if (event.key === 'Escape' && !event.isComposing) cancelDialog(event); }}
  aria-labelledby="world-item-title" class:with-component={selectedMaterial != null}>
  <div class="equipment-panel">
  <header>
    <div class="detail-art">
      <RelicImage image={item.image ?? equipment?.image}
        fallback={item.fallbackImage ?? item.fallback_image ?? equipment?.fallback_image} size={94} />
      <span aria-hidden="true">?</span>
    </div>
    <div class="item-heading">
      <div class="item-title-row">
        <h2 id="world-item-title">{item.name}</h2>
        <div class="item-actions">
          {#if !path.length && itemActions}{@render itemActions()}{/if}
          {#if path.length}
            <button type="button" class="back" onclick={() => changeProduct(true)}>Retour</button>
          {/if}
          {#if canonical && !relicId}
            <button type="button" aria-expanded={treeOpen} onclick={() => treeOpen = !treeOpen}>Arbre de fabrication</button>
          {/if}
          {#if onSources && item.name}
            <button type="button" onclick={() => navigate(onSources)}>Wiki</button>
          {/if}
          <button type="button" class="close" aria-label="Fermer la fiche" onclick={() => dialog.close()}>×</button>
        </div>
      </div>
      <p class="item-status">
        {#if activeSet}<span>Ensemble · {activeSet.parts_owned}/{activeSet.parts_total}</span>{/if}
        {#if equipment?.prime}<span class="prime">Prime</span>{/if}
        {#if equipment?.vaulted}<span class="vault">En voûte</span>{/if}
        {#if equipment?.mastered}<span class="owned">Maîtrisé</span>
        {:else if (equipment?.owned ?? item.owned) === true}<span class="owned">Possédé</span>
        {:else if (equipment?.owned ?? item.owned) === false}<span class="missing">Manquant</span>{/if}
        {#if equipment?.category}<small>{equipment.category}</small>{/if}
        {#if parent}
          <button type="button" class="parent-product" onclick={() => changeProduct(false)}>Composant de {parent.name}</button>
        {/if}
      </p>
      {#if !relicId}<p class="item-meta">Baro · {baroStatus}</p>{/if}
      {#if description}<p class="item-meta">{description}</p>{/if}
      {#if item.vendorOffer}
        {@const offer = item.vendorOffer}
        <p class="item-meta">
          {offer.name}{offer.cost ? ' · ' + offer.cost : ''}
          {#if Number.isFinite(offer.bonus)} · {offer.element ? offer.element + ' ' : ''}{format.format(offer.bonus)} %{/if}
          {#if Number.isFinite(offer.end)} · Jusqu’au {dateTime.format(offer.end)}{/if}
        </p>
      {/if}
    </div>
  </header>
  {#if relicId}
    <p role="status">{relicLoading ? 'Chargement des récompenses…' : 'Tables de récompenses indisponibles pour cette relique.'}</p>
  {:else}
  {#if treeOpen}
    <section aria-label="Arbre de fabrication">
      <h3>Arbre de fabrication</h3>
      {#if treeStatus}<p role="status">{treeStatus}</p>{/if}
      {#if tree?.root?.children?.length}
        <ul class="recipe-tree">{#each tree.root.children as node}{@render recipeBranch(node)}{/each}</ul>
      {/if}
      {#if onEquipment && (item.masterable || equipment?.category)}
        <button type="button" onclick={() => navigate(onEquipment)}>Ouvrir dans Maîtrise</button>
      {/if}
    </section>
  {/if}
  {#if groups.length || equipment?.recipes == null}
  <section aria-label={activeSet ? 'Pièces échangeables' : 'Composants'}>
    <h3>{activeSet ? 'Pièces échangeables' : 'Composants'}</h3>
    {#if recipeStatus && !activeSet}<p role="status">{recipeStatus}</p>{/if}
    {#each groups as recipe (recipe.blueprint)}
      {#if activeSet && recipe.blueprint && recipe === groups[1]}<h3>Recette de fabrication</h3>{/if}
      {#if recipe.blueprint && recipes.length > 1}<h4>{recipe.blueprint_name}</h4>{/if}
      <dl>
        {#each recipe.materials as material (material.id)}
          <div>
            <dt><button type="button" class="component-toggle" aria-expanded={selectedMaterial === material}
              aria-controls={selectedMaterial === material ? 'world-component-details' : undefined}
              onclick={(event) => selectMaterial(recipe, material, event)}>{material.name}</button></dt>
            <dd class:owned={material.available != null && BigInt(material.available) >= BigInt(material.needed)}
              class:partial={material.available != null && BigInt(material.available) > 0n && BigInt(material.available) < BigInt(material.needed)}
              class:missing={material.available != null && BigInt(material.available) === 0n}>
              {quantity(material.available)}/{quantity(material.needed)}
            </dd>
          </div>
        {:else}<div><dt>Aucun composant renseigné</dt></div>{/each}
      </dl>
    {/each}
  </section>
  {/if}
  {#if item.bounty}
    {@const drop = item.bounty}
    <section aria-label="Source de récompense">
      <h3>Source de récompense</h3>
      <p>{[drop.syndicate, drop.job, drop.levels?.join('–'), drop.stage, drop.rotation].filter(Boolean).join(' · ')}</p>
      {#if Number.isFinite(drop.chance) || drop.rarity}
        <p>{[rarityNames[drop.rarity] ?? drop.rarity, Number.isFinite(drop.chance) ? format.format(drop.chance) + ' %' : ''].filter(Boolean).join(' · ')}</p>
      {/if}
    </section>
  {/if}
  <section aria-label="warframe.market">
    <h3>warframe.market</h3>
    {#if marketStatus}<p role="status">{marketStatus}</p>{/if}
    {#if market?.average != null}
      <p>≈ {format.format(market.average)} platines · moyenne des ventes sur 48 h</p>
    {/if}
    {#if market?.slug}<button type="button" onclick={openMarket}>Ouvrir sur warframe.market</button>{/if}
  </section>
  {#if !path.length && itemDetails}{@render itemDetails()}{/if}
  {/if}
  </div>
    {#if selectedMaterial}
      <section id="world-component-details" class="component-detail" aria-labelledby="world-component-title">
        <div class="component-heading">
          <div class="item-actions">
            {#if onSources}<button type="button" onclick={() => navigate(onSources, selectedMaterial)}>Wiki</button>{/if}
            <button type="button" aria-label="Fermer le détail du composant" onclick={closeMaterial}>×</button>
          </div>
        </div>
        <header>
          {#if selectedMaterial.image || selectedMaterial.fallback_image}
            <div class="detail-art">
              <RelicImage image={selectedMaterial.image} fallback={selectedMaterial.fallback_image} size={94} />
              <span aria-hidden="true">?</span>
            </div>
          {/if}
          <div class="item-heading">
            <h4 id="world-component-title">{selectedMaterial.name}</h4>
            <p class="item-meta">{item.name}</p>
            <p class="item-meta">En stock · {quantity(selectedMaterial.available)} · Nécessaire · {quantity(selectedMaterial.needed)}</p>
          </div>
        </header>
        {#if hasGameRef(selectedMaterial.id)}
          {#if sourceError}
            <p role="status">Sources indisponibles pour le moment.</p>
          {:else if !componentSources}
            <p>Recherche des sources de butin…</p>
          {:else if componentSources.rows.length}
            <h4>{componentSources.blueprint_source ? 'Sources du schéma' : 'Sources de butin'}</h4>
            <ul class="component-drops">
              {#each showAllSources ? componentSources.rows : componentSources.rows.slice(0, 5) as source}
                <li>
                  {#if source.kind === 'Relique' && source.place_query}
                    {@const counts = equipment?.relic_stock?.[source.place_query.trim().toLowerCase()]}
                    {@const planner = metadata[source.place_query] ?? lookupLoadedRelic?.(source.place_query)?.relic}
                    <button class="source-row" type="button" aria-expanded={expanded === source}
                      onclick={event => toggleSource(source, counts, planner, event.currentTarget)}>
                    <span>{source.place}</span>
                    {#if planner?.vaulted != null}
                      <small class="vault" class:retired={planner.vaulted} title={planner.vaulted ? 'Archivée' : 'Non archivée'}>{planner.vaulted ? 'A' : 'N'}</small>
                    {/if}
                    {@render stockBadges(counts)}
                    <span class="source-chance">{source.chance == null ? '' : format.format(source.chance) + ' %'}</span>
                    {#if source.rarity}<span>({rarityNames[source.rarity] ?? source.rarity})</span>{/if}
                    <span aria-hidden="true">{expanded === source ? '⌄' : '›'}</span>
                    </button>
                    {#if expanded === source}
                      <div class="source-preview">
                        {#if preview}
                          {@const first = preview.variants.findIndex(Boolean)}
                          <div class="source-heading">
                            <RelicImage image={preview.image} fallback={relicIcons[preview.era]} size={32} />
                            <div><b>{preview.name.replace(/ Relic$/i, '')}</b>
                              <div class="source-stock">
                              {#if preview.vaulted != null}
                                <small class="vault" class:retired={preview.vaulted}>{preview.vaulted ? 'Archivée' : 'Non archivée'}</small>
                              {/if}
                              {@render stockBadges(counts)}
                              </div>
                            </div>
                            <button type="button" class="source-close" aria-label="Replier la relique"
                              onclick={() => { expanded = null; sourceButton?.focus({ preventScroll: true }); }}>×</button>
                          </div>
                          <div class="source-actions">
                            <button type="button" onclick={event => { relicQuote = {}; relicQuoteIssue = ''; detailButton = event.currentTarget; }}>Détail</button>
                            <button type="button" onclick={() => invoke('wiki_open_page', { page: preview.name, relic: true })
                              .catch(() => { if (expanded === source) previewError = 'Wiki indisponible.'; })}>Wiki</button>
                          </div>
                          <div class="source-rewards">
                            {#each sortRelicRewards(preview.variants[first].rewards) as drop}
                              <div class="source-drop">
                                <RelicImage image={drop.image} fallback={drop.fallback_image} size={22} />
                                <span>{drop.name}</span>
                                {#if drop.rarity}<small data-rarity={drop.rarity}>{rarityNames[drop.rarity] ?? drop.rarity}</small>{/if}
                                {#if !drop.rarity}<strong>{format.format(drop.chance)} %</strong>{/if}
                              </div>
                            {/each}
                          </div>
                        {/if}
                        {#if previewError || !preview}<p role="status">{previewError || 'Lecture des récompenses…'}</p>{/if}
                      </div>
                    {/if}
                  {:else}
                  <span>{source.place}</span>
                  {#if source.chance != null}<strong>{format.format(source.chance)} %</strong>{/if}
                  {#if source.rarity}<span>({rarityNames[source.rarity] ?? source.rarity})</span>{/if}
                  {/if}
                </li>
              {/each}
            </ul>
            {#if componentSources.rows.length > 5}
              <button type="button" class="component-toggle" aria-expanded={showAllSources}
                onclick={() => { showAllSources = !showAllSources; }}>
                {showAllSources ? 'Afficher moins' : 'Afficher les ' + componentSources.rows.length + ' sources'}
              </button>
            {/if}
            {#if onSources && componentSources.total > componentSources.rows.length}
              <button type="button" onclick={() => navigate(onSources, selectedMaterial)}>Toutes les sources dans le Wiki</button>
            {/if}
          {/if}
        {/if}
        <h4>warframe.market</h4>
        {#if componentStatus}<p role="status">{componentStatus}</p>{/if}
        {#if componentQuote?.blueprint}<p>Prix du schéma</p>{/if}
        {#if componentQuote?.average != null}
          <p>≈ {format.format(componentQuote.average)} platines · moyenne des ventes sur 48 h</p>
        {/if}
        <div class="component-actions">
          {#if componentQuote?.slug}<button type="button" onclick={openComponentMarket}>Ouvrir sur warframe.market</button>{/if}
        </div>
      </section>
    {/if}
</dialog>
{#if detailButton && preview}
  <RelicDetail relic={preview} stockKnown={preview.counts.every(Number.isFinite)} initialGrade={preview.variants.findIndex(Boolean)} initialSquad={1} {grades}
    {quoteFor} quoteBusy={relicQuoteBusy} quoteIssue={relicQuoteIssue}
    onLoadQuotes={loadRelicQuotes} onMarket={openRewardMarket} {onSources} onClose={closeDetail} />
{/if}
{/if}

<style>
  .source-row { display: flex; flex-wrap: wrap; align-items: center; gap: .35rem; text-align: start; width: 100%; background: transparent; padding: .3rem; border: 0; }
  .source-row:hover, .source-row[aria-expanded=true] { background: var(--border); }
  .source-row .vault, .source-stock .vault { color: #63b2ff; background: #63b2ff20; border-radius: .25rem; padding: .1rem .3rem; }
  .vault.retired { color: #ff8080; background: #ff808020; }
  .source-heading { display: flex; align-items: center; gap: .4rem; padding-bottom: .45rem; border-bottom: 1px solid var(--border); font-size: max(12px, .9rem); line-height: 1.2; }
  .source-stock { display: flex; flex-wrap: wrap; align-items: center; gap: .35rem; margin-top: .2rem; }
  .source-heading .source-close { align-self: flex-start; margin-left: auto; padding: 0 .25rem; min-height: 0; background: transparent; border: 0; color: var(--muted); }
  .source-rewards { max-height: 240px; overflow: auto; }
  .source-drop { align-items: center; font-size: var(--type-small); }
  .source-drop + .source-drop { border-top: 1px dashed var(--border); }
  .source-drop span { flex: 1; min-width: 0; }
  .source-drop small[data-rarity="Rare"] { color: var(--accent); }
  .source-drop small[data-rarity="Common"] { color: #d69a72; }
  .source-chance { margin-inline-start: auto; color: var(--accent); }
  .source-preview { width: 100%; min-width: 0; padding: .65rem .8rem; border-radius: .5rem; border: 1px solid var(--border); background: var(--reward-card); }
  .source-actions, .source-drop { display: flex; gap: .6rem; justify-content: space-between; padding-block: .25rem; }
  .source-actions { padding-block: .5rem; }
  .source-actions button { flex: 1; padding: .15rem .5rem; min-height: 1.6rem; font-size: var(--type-small); color: var(--muted); }
  .source-actions button:first-child { color: var(--accent); border-color: color-mix(in srgb, var(--accent) 50%, transparent); }
  dialog { inline-size: min(620px, 90vw); max-block-size: 85dvh; overflow: auto; padding: 1rem; color: inherit; background: var(--panel); border: 1px solid var(--border); border-radius: .85rem; }
  dialog::backdrop { background: rgb(0 0 0 / .55); }
  header { display: flex; gap: .9rem; align-items: flex-start; }
  .detail-art { flex: 0 0 min(108px, 26%); aspect-ratio: 1; display: grid; place-items: center; background: var(--control); border-radius: .65rem; }
  .detail-art :global(img) { max-inline-size: 87%; block-size: auto; aspect-ratio: 1; }
  .detail-art:has(:global(img)) span { display: none; }
  .detail-art span { color: var(--muted); border: 2px dashed; border-radius: .4rem; padding: 0 .45rem; opacity: .4; font-size: 1.25rem; }
  .item-heading { flex: 1; min-inline-size: 0; overflow-wrap: anywhere; }
  .item-heading h2 { margin: 0; font-size: 1.45rem; line-height: 1.15; }
  .item-title-row, .item-status, .item-actions { display: flex; flex-wrap: wrap; align-items: center; gap: .4rem; }
  .item-title-row { justify-content: space-between; }
  .item-actions { margin-inline-start: auto; }
  .item-actions :global(button), .parent-product { padding: .1rem .42rem; background: none; font-size: var(--type-small); color: var(--muted); }
  .item-actions :global(button[aria-pressed=true]) { color: var(--accent); border-color: currentColor; }
  .parent-product { color: var(--muted); }
  .parent-product:hover { color: var(--accent); border-color: var(--accent); }
  .item-status { margin-block: .45rem .2rem; }
  .item-status span { background: color-mix(in srgb, currentColor 12%, var(--panel)); border-radius: .25rem; padding: .1rem .4rem; font-size: var(--type-small); font-weight: 700; text-transform: uppercase; }
  .item-status small, .item-meta { color: var(--muted); }
  .item-meta { margin-block: .25rem; font-size: max(12px, .875rem); line-height: 1.35; }
  .partial { color: var(--warning); }
  .owned { color: var(--success); }
  .prime { color: var(--accent); }
  .vault, .missing { color: var(--electron-danger); }
  section { margin-block-start: 1rem; }
  section :is(h3, h4, p) { margin-block: .4rem; }
  dl { margin: .4rem 0; }
  dl > div { position: relative; display: flex; align-items: baseline; justify-content: space-between; gap: .8rem; padding-block: .35rem; border-block-end: 1px dashed var(--border); }
  dl > div:last-child { border-block-end: 0; }
  dl > div:hover { background: var(--control); }
  dl > div:has([aria-expanded=true]) { background: var(--selected); }
  dt .component-toggle { padding: 0; border: 0; font: inherit; color: inherit; }
  dt .component-toggle::after { content: ''; position: absolute; inset: 0; }
  dd { margin: 0; white-space: nowrap; font-variant-numeric: tabular-nums; }
  .component-toggle { padding: .2rem .35rem; background: none; text-align: start; }
  .component-toggle[aria-expanded="true"] { color: var(--accent); border-color: currentColor; }
  .component-detail { margin: 0; border-block-start: 1px solid var(--border); }
  .component-detail header { margin-block-start: .5rem; }
  .component-detail header h4 { font-size: 1.35rem; margin: 0; }
  .component-detail > h4 { margin-block-start: 1.4rem; }
  .with-component { padding: 0; inline-size: min(1020px, 90vw); max-block-size: 85dvh; }
  .with-component > * { min-inline-size: 0; overflow-wrap: anywhere; padding: 1rem; }
  @media (min-width: 760px) {
    /* Electron DetailModalBase uses a 620px equipment panel and 400px component panel. */
    .with-component[open] { display: grid; grid-template-columns: minmax(0, 620fr) minmax(0, 400fr); overflow: hidden; }
    .with-component > * { overflow: auto; max-block-size: calc(85dvh - 2px); }
    .component-detail { border-block-start: 0; border-inline-start: 1px solid var(--border); }
  }
  .component-heading, .component-actions { display: flex; flex-wrap: wrap; align-items: center; gap: .4rem; }
  .component-heading { justify-content: space-between; }
  .component-drops { padding: 0; margin: 0; list-style: none; }
  .component-drops li { display: flex; flex-wrap: wrap; align-items: baseline; gap: .5rem; padding-block: .375rem; overflow-wrap: anywhere; }
  .component-drops li + li { border-block-start: 1px dashed var(--border); }
  .component-drops strong { color: var(--accent); font-size: var(--type-small); white-space: nowrap; }
  .relic-stock { color: var(--success); border: 1px solid currentColor; border-radius: 999px; padding: 0 .3rem; font-size: var(--type-caption); }
  .component-drops span + span, .component-drops strong + span { color: var(--muted); }
  .recipe-tree { padding-inline-start: 1.2rem; }
</style>
