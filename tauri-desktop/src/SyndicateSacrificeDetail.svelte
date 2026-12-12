<script>
  import { onMount, tick, untrack } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import RelicImage from './RelicImage.svelte';
  import { sourceRelic } from './relicSource.js';
  import RelicDetail from './RelicDetail.svelte';
  import { bestMarketOrder } from './marketFavorites.js';
  import { foundryDuration } from './foundryDuration.js';
  import { excludeFoundryClaims } from './syndicateSettings.js';
  import { filterExpandedRecipeChildren, filterRecipeTree, summarizeRecipeTree } from './syndicateRecipeTree.js';
  import SyndicateRecipeViewport from './SyndicateRecipeViewport.svelte';
  import SyndicateReservations from './SyndicateReservations.svelte';
  import { recipeNodeAt, replaySacrificeRecipe } from './syndicateRecipeRefresh.js';
  import { baroCurrentOffer, baroLastSeen } from './syndicateBaro.js';

  let { item, relicStock, inventoryRevision, stockFresh, recipeProtection, onSources, onMarket, onClose,
    lookupLoadedRelic, quoteFor, quoteBusy, quoteIssue, onLoadRelicQuotes, loadBaroHistory } = $props();
  let dialog;
  const acquisition = $state({});
  let modalClosed = false;
  const previewId = $derived(item.id);
  let itemPreview = $state.raw(null);
  const componentRecipes = $derived(itemPreview?.detail?.recipes?.filter(recipe => recipe.materials.length) ?? []);
  let wikiError = $state('');
  const prices = $state({});
  const relicSources = $state({});
  const parents = $state({});
  let parentDetail = $state.raw(null);
  let parentHeading = $state(null);
  let baroHistory = $state.raw(null);
  let baroBusy = $state(false);
  let baroError = $state('');
  let baroNow = $state(Date.now());
  const baroDate = new Intl.DateTimeFormat('fr-FR', { dateStyle: 'medium' });
  const baroTime = new Intl.DateTimeFormat('fr-FR', { dateStyle: 'medium', timeStyle: 'short' });

  $effect(() => {
    const now = baroNow;
    const expiry = baroHistory?.history?.visits?.reduce((next, visit) =>
      visit.activation <= now && now < visit.expiry ? Math.min(next, visit.expiry) : next,
    Infinity);
    if (!Number.isFinite(expiry)) return;
    const timer = setTimeout(() => { baroNow = Date.now(); }, Math.min(expiry - now, 2_147_483_647));
    return () => clearTimeout(timer);
  });
  let detailedSource = $state.raw(null);
  let recipeTree = $state.raw(null);
  let recipeRequest = $state.raw(null);
  let recipeVisible = $state(false);
  let recipeBusy = $state(false);
  let lastRecipeRefresh = $state.raw(null);
  let recipeStatus = $state('');
  let recipeHistory = $state.raw([]);
  let recipeBranches = $state({});
  let recipeHeading = $state(null);
  let recipeToggle = $state(null);
  let recipeViewport = $state(null);
  let selectedComponent = $state(null);
  let componentHeading = $state(null);
  let componentRecipeButton = $state(null);
  let hideCompleted = $state(false);
  let hideBlueprints = $state(false);
  const treeFilters = $derived({ hideCompleted, hideBlueprints });
  const visibleRecipe = $derived(recipeTree && filterRecipeTree(recipeTree.root, treeFilters));
  const recipeSummary = $derived(recipeTree && summarizeRecipeTree(recipeTree.root));
  const recipeButtons = new Map();
  const inlineDepthLimit = 3;
  const refinements = [['Intact', 'Intacte'], ['Exceptional', 'Exceptionnelle'], ['Flawless', 'Impeccable'], ['Radiant', 'Éclatante']];
  const refinementLabels = refinements.map(([, label]) => label);
  const amount = new Intl.NumberFormat('fr-FR', { maximumFractionDigits: 4 });
  const date = new Intl.DateTimeFormat('fr-FR', { dateStyle: 'short', timeStyle: 'short' });
  const missing = $derived(Math.max(0, item.count - item.owned));
  const rootRequest = $derived(recipeHistory[0]?.request ?? recipeRequest);
  const recipeStale = $derived(Boolean(recipeRequest &&
    (!stockFresh || recipeRequest.revision !== inventoryRevision ||
      (rootRequest.contextual && rootRequest.quantity !== String(item.count)))));
  $effect(() => {
    if (!stockFresh || !recipeStale || recipeBusy || (!recipeVisible && !selectedComponent)) return;
    const key = JSON.stringify([inventoryRevision, item.count]);
    if (key === lastRecipeRefresh) return;
    lastRecipeRefresh = key;
    untrack(() => void recalculateRecipe());
  });
  const showItemDetails = $derived(!recipeVisible && selectedComponent === null);
  let partSelection = $state.raw(null);
  const part = $derived(showItemDetails && partSelection
    ? componentRecipes.find(recipe => recipe.blueprint === partSelection.blueprint)
      ?.materials.find(material => material.id === partSelection.id)
    : null);
  const priceTarget = $derived(selectedComponent?.node ?? part ?? (showItemDetails ? item : null));

  function selectPart(recipe, material, trigger) {
    if (part === material) {
      partSelection = null;
      return;
    }
    partSelection = { blueprint: recipe.blueprint, id: material.id, trigger };
    if (!acquisition[material.id]?.rows) void loadSources(material);
  }

  function closePart() {
    partSelection?.trigger.focus();
    partSelection = null;
  }
  const platinum = value => amount.format(value) + (value < 2 ? ' platine' : ' platines');
  const treeAmount = value => amount.format(BigInt(value));
  const searchSources = (target, page, ownedRelicSources) => invoke('wiki_search', {
    query: target.name, itemId: target.id, mode: 'item', exact: true, component: target.id !== item.id, page, reload: false, ownedRelicSources,
  });
  const searchRecipe = (id, quantity, revision) => invoke('item_recipe_tree', {
    itemId: id, quantity, excludePending: excludeFoundryClaims(), expectedInventoryRevision: revision,
  });
  const ownedRelic = row => row.kind === 'Relique' && row.place_query
    ? relicStock?.[row.place_query.trim().toLowerCase()] : null;

  function acquisitionFor(item) {
    acquisition[item.id] ??= {
      rows: null, error: '', busy: false, expanded: false, next: 0,
      owned: Object.entries(relicStock ?? {}).filter(([, counts]) => counts.some(Boolean)).map(([key]) => key),
    };
    return acquisition[item.id];
  }

  async function loadSources(item, all = false) {
    void loadParent(item);
    const sources = acquisitionFor(item);
    if (sources.busy || sources.next == null) return;
    sources.busy = true;
    sources.error = '';
    try {
      do {
        const page = sources.next;
        const response = await searchSources(item, page, sources.owned);
        if (modalClosed || acquisition[item.id] !== sources) return;
        if (response.page != null && response.page !== page) throw new Error('Page inattendue');
        sources.rows = [...(sources.rows ?? []), ...response.rows];
        sources.blueprint = response.blueprint_source;
        sources.total = response.total ?? sources.rows.length;
        sources.next = page + 1 < (response.pages ?? 1) ? page + 1 : null;
      } while (all && sources.expanded && sources.next != null);
    } catch {
      sources.error = 'Les tables de butin sont indisponibles pour le moment.';
    } finally { sources.busy = false; }
  }

  async function loadParent(item) {
    if (item.id in parents) return;
    parents[item.id] = null;
    try {
      const { item_parent } = await invoke('wiki_search', {
        query: '', itemId: item.id, mode: 'parent', page: 0, reload: false,
      });
      if (!modalClosed) parents[item.id] = item_parent;
    } catch {
      delete parents[item.id];
    }
  }

  async function openParent(parent, trigger) {
    parentDetail = { parent, trigger };
    if (!acquisition[parent.id]?.rows) void loadSources(parent);
    await tick();
    parentHeading?.focus();
  }

  async function closeParent() {
    const trigger = parentDetail?.trigger;
    parentDetail = null;
    await tick();
    if (trigger?.isConnected && dialog.open) trigger.focus();
  }

  async function showBaro() {
    baroNow = Date.now();
    if (baroHistory?.history || baroBusy) return;
    baroBusy = true;
    baroError = '';
    try { baroHistory = await loadBaroHistory(); }
    catch { baroError = 'Historique de Baro indisponible.'; }
    finally { baroBusy = false; }
  }

  function toggleSources(item, sources) {
    sources.expanded = !sources.expanded;
    if (sources.expanded) void loadSources(item, true);
  }

  onMount(() => {
    let removeBackdropFallback;
    if ('closedBy' in dialog) dialog.closedBy = 'any';
    else removeBackdropFallback = listenForBackdropDismiss(dialog);
    dialog.showModal();
    void showBaro();
    void loadSources(item);
    return () => {
      modalClosed = true;
      removeBackdropFallback?.();
    };
  });

  $effect(() => {
    const id = previewId;
    const revision = inventoryRevision;
    if (typeof id !== 'string' || !id.startsWith('/Lotus/')) return;
    let active = true;
    void invoke('world_item_detail', { id }).then(detail => {
      if (active && !modalClosed) itemPreview = { detail, revision };
    }).catch(() => {});
    return () => { active = false; };
  });

  $effect(() => {
    const id = priceTarget?.id;
    if (!id) return;
    untrack(() => {
      if (!prices[id]) void loadAverage(id);
    });
  });

  async function openWiki(target, relic = false) {
    wikiError = '';
    try { await invoke('wiki_open_page', { page: target.name, ...(relic ? { relic: true } : { itemId: target.id }) }); }
    catch (reason) { wikiError = String(reason); }
  }

  async function loadRelicSource(query) {
    relicSources[query] ??= {};
    const source = relicSources[query];
    if (source.busy || source.rewards) return;
    source.busy = true;
    source.error = '';
    try {
      const { relic } = await invoke('wiki_search', { query, mode: 'place', exact: true, page: 0, reload: false });
      const refinement = refinements.find(([key]) => relic?.[key]?.length)?.[0];
      if (!refinement) {
        source.error = 'Aucune récompense trouvée pour cette relique.';
        return;
      }
      source.rewards = relic;
      source.refinement = refinement;
    } catch {
      source.error = 'Les récompenses de cette relique sont indisponibles.';
    } finally { source.busy = false; }
  }

  function openDetailedSource(row, source, trigger) {
    const loaded = lookupLoadedRelic?.(row.place_query);
    const planner = loaded?.relic;
    const sameInventory = inventoryRevision != null && loaded?.inventoryRevision === inventoryRevision;
    detailedSource = {
      trigger,
      grade: refinements.findIndex(([key]) => key === source.refinement),
      relic: sourceRelic(row.place_query, source.rewards, ownedRelic(row), planner, sameInventory),
    };
  }

  async function closeDetailedSource() {
    const trigger = detailedSource?.trigger;
    detailedSource = null;
    await tick();
    if (trigger?.isConnected && dialog.open) trigger.focus();
  }

  async function loadMarket(id) {
    const price = prices[id];
    if (!price || price.marketBusy) return;
    price.marketBusy = true;
    price.market = null;
    price.marketStatus = '';
    try {
      const offers = await invoke('market_offers', {
        key: { by: 'gameRef', value: id }, rank: null, subtype: null, full: false,
      });
      if (offers.item?.game_ref !== id) {
        price.marketStatus = 'Correspondance exacte indisponible sur warframe.market.';
        return;
      }
      price.market = offers.item;
      const order = bestMarketOrder(offers, 'buy');
      price.marketStatus = order
        ? `Offre de vente la plus basse · ${platinum(order.platinum / order.per_trade)} par unité`
        : 'Aucune offre de vente publique pour cet objet.';
    } catch (reason) {
      price.marketStatus = String(reason);
    } finally {
      price.marketBusy = false;
    }
  }

  async function loadAverage(id, trigger) {
    prices[id] ??= {};
    const price = prices[id];
    if (price.averageBusy) return;
    price.averageBusy = true;
    price.lastSale = null;
    try {
      const history = await invoke('market_closed_average', { gameRef: id });
      price.noMarketMatch = history.game_ref !== id;
      if (price.noMarketMatch) price.averageStatus = 'Aucune fiche correspondante sur warframe.market.';
      else {
        price.historySlug = history.slug;
        price.averageStatus = history.average == null ? 'Aucune vente conclue exploitable sur les dernières 48 h.'
          : `Moyenne pondérée des ventes conclues sur 48 h · ${platinum(history.average)}`;
        price.lastSale = history.last_sale_ms;
      }
    } catch (reason) {
      // The command reports a missing exact catalog entry separately from transport failures.
      const message = reason instanceof Error ? reason.message : reason;
      price.noMarketMatch = message === 'Correspondance exacte indisponible sur warframe.market.';
      price.averageStatus = price.noMarketMatch
        ? 'Aucune fiche correspondante sur warframe.market.'
        : 'Historique des ventes indisponible.';
    } finally {
      price.averageBusy = false;
    }
    if (price.noMarketMatch) {
      price.historySlug = null;
      price.market = null;
      if (trigger && document.activeElement === trigger) {
        const status = trigger.closest('.sacrifice-market')?.querySelector('[role="status"]');
        await tick();
        status?.focus({ preventScroll: true });
      }
    }
  }

  async function openMarketPage(price, slug) {
    price.openError = '';
    try { await invoke('market_open_item', { slug }); }
    catch {
      price.openError = 'Impossible d’ouvrir la page warframe.market dans le navigateur.';
    }
  }

  function navigate(action, target = item) {
    dialog.close();
    const { id, name, mode, refinement } = target;
    action({ id, name, mode, refinement });
  }

  async function inspectComponent(node, path, trigger) {
    selectedComponent = { node, path, trigger, recipeStatus: '' };
    if (node.id !== item.id) delete acquisition[node.id];
    if (!acquisition[node.id]?.rows) void loadSources(node);
    await tick();
    componentHeading?.focus();
  }

  async function backToRecipe() {
    const trigger = selectedComponent?.trigger;
    selectedComponent = null;
    await tick();
    (trigger?.isConnected ? trigger : recipeHeading)?.focus();
  }

  async function loadRecipe(id = item.id, { component = null, quantity = null, returnKey = null, nodePath = null } = {}) {
    if (recipeBusy || !stockFresh || recipeStale) return;
    const revision = inventoryRevision;
    const contextual = !recipeTree && id === item.id && quantity == null;
    if (contextual) quantity = String(item.count);
    recipeBusy = true;
    const setStatus = (message) => {
      if (component) component.recipeStatus = message;
      else recipeStatus = message;
    };
    setStatus('');
    try {
      const next = await searchRecipe(id, quantity, revision);
      if (modalClosed || !stockFresh || inventoryRevision !== revision ||
          (contextual && quantity !== String(item.count)) || (component && selectedComponent !== component)) return;
      if (!next) {
        setStatus('Aucune recette exacte trouvée dans le catalogue.');
        return;
      }
      if (recipeTree) {
        recipeHistory = [...recipeHistory.slice(-11), {
          tree: recipeTree, request: recipeRequest, visible: recipeVisible, returnKey, component, branches: recipeBranches,
          transition: { nodePath: component?.path ?? nodePath, quantityField: component ? 'needed' : 'missing' },
        }];
      }
      selectedComponent = null;
      recipeTree = next;
      recipeRequest = { id, quantity, revision, contextual };
      recipeBranches = {};
      recipeVisible = true;
      await tick();
      await fitRecipe();
      recipeHeading?.focus();
    } catch (reason) {
      setStatus(String(reason));
    } finally { recipeBusy = false; }
  }

  async function previousRecipe() {
    const previous = recipeHistory.at(-1);
    if (!previous || recipeBusy) return;
    recipeHistory = recipeHistory.slice(0, -1);
    recipeTree = previous.tree;
    recipeRequest = previous.request;
    recipeVisible = previous.visible;
    recipeBranches = previous.branches;
    selectedComponent = previous.component;
    lastRecipeRefresh = null;
    recipeStatus = '';
    await tick();
    if (recipeVisible && !selectedComponent) await fitRecipe();
    (previous.component ? componentRecipeButton : recipeButtons.get(previous.returnKey) ?? recipeHeading)?.focus();
  }

  async function recalculateRecipe() {
    if (!stockFresh || !recipeStale || recipeBusy) return;
    const quantity = String(item.count);
    const revision = inventoryRevision;
    recipeBusy = true;
    recipeStatus = '';
    try {
      const open = { tree: recipeTree, request: recipeRequest, branches: recipeBranches };
      const history = rootRequest.contextual ? [...recipeHistory, open] : [{
        request: { id: item.id, contextual: true }, branches: {},
      }];
      const frames = await replaySacrificeRecipe(history, quantity, (id, amount) => {
        if (modalClosed || !stockFresh || inventoryRevision !== revision || quantity !== String(item.count)) {
          throw new Error('L’inventaire a changé pendant le recalcul.');
        }
        return searchRecipe(id, amount, revision);
      });
      if (modalClosed || !stockFresh || inventoryRevision !== revision || quantity !== String(item.count)) return;
      if (!frames.length) {
        recipeStatus = 'Aucune recette exacte trouvée dans le catalogue.';
        return;
      }
      const refreshed = frames.map(frame => ({
        ...frame,
        request: { ...frame.request, revision, quantity: frame.quantity },
        component: refreshComponent(frame.component, frame),
      }));
      const next = refreshed.pop();
      const focused = document.activeElement;
      selectedComponent = frames.length === recipeHistory.length + 1
        ? refreshComponent(selectedComponent, next) : next.component;
      recipeHistory = refreshed;
      recipeTree = next.tree;
      recipeRequest = next.request;
      recipeBranches = next.branches;
      await tick();
      if (focused && (!focused.isConnected || focused.closest('[hidden]')) && dialog.open) {
        (selectedComponent ? componentHeading : recipeVisible ? recipeHeading : recipeToggle)?.focus();
      }
    } catch (reason) {
      if (!modalClosed && inventoryRevision === revision) recipeStatus = String(reason);
    } finally { recipeBusy = false; }
  }

  function refreshComponent(component, frame) {
    if (!component) return null;
    const node = recipeNodeAt(frame.tree.root, frame.branches, component.path);
    return node ? { ...component, node } : null;
  }

  async function toggleRecipeVisibility() {
    partSelection = null;
    if (!recipeTree) {
      await loadRecipe();
      return;
    }
    recipeVisible = !recipeVisible;
    await tick();
    (recipeVisible ? recipeHeading : recipeToggle)?.focus();
  }

  function dismissNestedDetails() {
    if (parentDetail) {
      void closeParent();
    } else if (part) {
      closePart();
    } else if (selectedComponent) {
      void backToRecipe();
    } else if (recipeVisible) {
      void toggleRecipeVisibility();
    } else return false;
    return true;
  }

  function cancelDialog(event) {
    if (dismissNestedDetails()) event.preventDefault();
  }

  function listenForBackdropDismiss(element) {
    let pressOutside = false;
    function isBackdrop(event) {
      if (event.target !== element) return false;
      const { left, right, top, bottom } = element.getBoundingClientRect();
      return event.clientX < left || event.clientX > right || event.clientY < top || event.clientY > bottom;
    }
    function pointerDown(event) {
      pressOutside = event.isPrimary && event.button === 0 && isBackdrop(event);
    }
    function click(event) {
      const shouldDismiss = pressOutside && isBackdrop(event);
      pressOutside = false;
      if (shouldDismiss && !dismissNestedDetails()) element.close();
    }
    element.addEventListener('pointerdown', pointerDown);
    element.addEventListener('click', click);
    return () => {
      element.removeEventListener('pointerdown', pointerDown);
      element.removeEventListener('click', click);
    };
  }

  function rememberRecipeButton(button, key) {
    recipeButtons.set(key, button);
    return { destroy: () => { if (recipeButtons.get(key) === button) recipeButtons.delete(key); } };
  }

  async function fitRecipe(trigger) {
    await recipeViewport?.fit();
    if (trigger && trigger === document.activeElement) {
      trigger.scrollIntoView({ block: 'nearest', inline: 'nearest' });
    }
  }

  async function toggleRecipeBranch(node, path, ancestors, trigger) {
    const key = JSON.stringify(path);
    if (recipeBranches[key]?.children) {
      recipeBranches[key].open = !recipeBranches[key].open;
      await fitRecipe(trigger);
      return;
    }
    if (!stockFresh || recipeStale) return;
    const revision = inventoryRevision;
    if (recipeBranches[key]?.busy || recipeBranches[key]?.unavailable) return;
    recipeBranches[key] = { open: false, busy: true, children: null, status: '', unavailable: false };
    const branch = recipeBranches[key];
    try {
      const recipe = await searchRecipe(node.id, node.missing, revision);
      if (modalClosed || !stockFresh || inventoryRevision !== revision) return;
      if (!recipe?.root.children.length || ancestors.includes(recipe.root.id)) {
        branch.status = 'Aucune recette supplémentaire pour ce composant.';
        branch.unavailable = true;
        return;
      }
      branch.children = recipe.root.children.map(child => ({ ...child, children: [] }));
      branch.product = recipe.root.id;
      branch.open = true;
      if (recipeBranches[key] === branch && trigger.isConnected) await fitRecipe(trigger);
    } catch {
      branch.status = 'La recette du composant est indisponible.';
    } finally { branch.busy = false; }
  }
</script>

{#snippet marketPrice(target, price)}
  {@const slug = price?.historySlug ?? price?.market?.slug}
  <section class="sacrifice-market" aria-label="warframe.market">
    <h3>warframe.market{target.id !== item.id ? ' · ' + target.name : ''}</h3>
    <div role="status" tabindex="-1">
      {#if price?.averageBusy || !price?.averageStatus}
        <p>Consultation de l’historique des ventes…</p>
      {:else}
        <p>{price.averageStatus}</p>
      {/if}
      {#if price?.lastSale != null}<p>Dernière vente prise en compte · {date.format(price.lastSale)}</p>{/if}
    </div>
    {#if price?.averageStatus && !price.noMarketMatch}
      <div class="detail-title">
        {#if slug}<button type="button" onclick={() => openMarketPage(price, slug)}>Ouvrir sur warframe.market</button>{/if}
        <button type="button" aria-disabled={price.averageBusy}
          onclick={(event) => loadAverage(target.id, event.currentTarget)}>Actualiser l’historique des ventes</button>
        <button type="button" aria-disabled={price.marketBusy ?? false}
          onclick={() => loadMarket(target.id)}>Consulter les offres publiques</button>
        {#if price.market}<button type="button" onclick={() => navigate(onMarket, target)}>Voir les offres dans Marché</button>{/if}
      </div>
      <div role="status">
        {#if price.marketBusy}<p>Consultation des offres publiques…</p>{/if}
        {#if price.marketStatus}<p>{price.marketStatus}</p>{/if}
        {#if price.openError}<p>{price.openError}</p>{/if}
      </div>
    {/if}
  </section>
{/snippet}

{#snippet sourceRow(row)}
  <strong>{row.place}</strong>
  <span>{row.kind}{row.mode ? ' · ' + row.mode : ''}</span>
  {#if row.standing != null}
    <span>{amount.format(row.standing)} points de réputation</span>
  {:else if row.chance != null}
    <span>{amount.format(row.chance)} %</span>
  {/if}
{/snippet}

{#snippet acquisitionList(item, sources)}
  {#if sources?.rows?.length}
    <ul class="sources">
      {#each sources.expanded ? sources.rows : sources.rows.slice(0, 5) as row (row)}
        <li>
          {#if row.kind === 'Relique' && row.place_query}
            {@const source = relicSources[row.place_query]}
            {@const owned = ownedRelic(row)}
            <details class="relic-source" ontoggle={(event) => {
              if (event.currentTarget.open && !source) void loadRelicSource(row.place_query);
            }}>
              <summary>
                {@render sourceRow(row)}
                {#if owned?.some(Boolean)}
                  <span>{refinements.map(([, label], index) => owned[index] ? label + ' × ' + amount.format(owned[index]) : '').filter(Boolean).join(' · ')}</span>
                {/if}
              </summary>
              {#if source?.busy}
                <p role="status">Recherche des récompenses…</p>
              {:else if source?.error}
                <p role="status">{source.error}</p>
                <button type="button" onclick={() => loadRelicSource(row.place_query)}>Réessayer</button>
              {:else if source?.refinement}
                <label>Raffinement
                  <select bind:value={source.refinement}>
                    {#each refinements as [key, label] (key)}
                      {#if source.rewards[key]?.length}<option value={key}>{label}</option>{/if}
                    {/each}
                  </select>
                </label>
                <ul>
                  {#each source.rewards[source.refinement] as reward}
                    <li>{reward.item} · {amount.format(reward.chance)} %</li>
                  {/each}
                </ul>
              {/if}
              {#if source?.refinement}
                <button type="button" onclick={(event) => openDetailedSource(row, source, event.currentTarget)}>
                  Ouvrir le détail de la relique
                </button>
              {/if}
              <button type="button" onclick={() => navigate(onSources, {
                name: row.place_query, mode: 'place', refinement: source?.refinement,
              })}>Détail de cette relique dans l’onglet Wiki</button>
              <button type="button" onclick={() => openWiki({ name: row.place_query }, true)}>Ouvrir cette relique sur le Wiki</button>
            </details>
          {:else}
            {@render sourceRow(row)}
          {/if}
        </li>
      {/each}
    </ul>
  {:else if sources?.rows && !sources.next}
    <p>Aucune source trouvée dans les tables de butin.</p>
  {/if}
  {#if sources?.total > 5}
    <button type="button" aria-expanded={sources.expanded} onclick={() => toggleSources(item, sources)}>
      {sources.expanded ? 'Afficher moins de sources' : `Voir les ${amount.format(sources.total)} sources`}
    </button>
  {/if}
  {#if sources?.error}
    <p role="alert">{sources.error}</p>
    <button type="button" onclick={() => loadSources(item, sources.expanded)}>Réessayer les sources</button>
  {:else if sources?.busy || !sources}
    <p role="status">Recherche des sources…</p>
  {/if}
{/snippet}

{#snippet recipeNode(node, ancestors = [], expansionDepth = 0)}
  {@const path = [...ancestors, node.id]}
  {@const returnKey = 'branch:' + JSON.stringify(path)}
  {@const branch = recipeBranches[JSON.stringify(path)]}
  {@const canExpand = ancestors.length && !node.children.length && !node.childrenHidden
    && node.recipe_product_id && BigInt(node.missing) > 0n
    && !ancestors.includes(node.id) && !ancestors.includes(node.recipe_product_id)}
  {@const expanded = branch?.open ? filterExpandedRecipeChildren(branch.children, treeFilters) : []}
  {@const expandedPath = branch?.open && branch.product !== node.id ? [...path, branch.product] : path}
  {@const stockId = 'recipe-stock-' + encodeURIComponent(JSON.stringify(path))}
  {@const stock = `${treeAmount(node.owned)} / ${treeAmount(node.needed)} en stock`}
  {#snippet cardFace()}
    <span class="recipe-card-image"><RelicImage image={node.image} fallback={node.fallback_image} size={48} /></span>
    <strong>{node.name}</strong>
  {/snippet}
  <li class="recipe-node">
    <article class="recipe-card" class:covered={BigInt(node.missing) === 0n}>
      {#if ancestors.length && !node.children.length}
        <button class="recipe-card-face" type="button" aria-label={node.name + ' · sources d’acquisition'}
          aria-describedby={stockId}
          onclick={(event) => inspectComponent(node, path, event.currentTarget)}>{@render cardFace()}</button>
      {:else}
        <div class="recipe-card-face">{@render cardFace()}</div>
      {/if}
      <small id={stockId}>{stock}</small>
      {#if node.is_blueprint}<small>Schéma</small>{/if}
      {#if node.output != null}
        <p>{treeAmount(node.output)} par fabrication
          {#if node.credits != null} · {treeAmount(node.credits)} crédits{/if}
          {#if node.seconds != null} · {foundryDuration(node.seconds)}{/if}</p>
      {/if}
      {#if canExpand && expansionDepth === inlineDepthLimit}
        <button type="button" aria-disabled={recipeBusy || recipeStale} use:rememberRecipeButton={returnKey}
          aria-label={'Ouvrir la recette de ' + node.name + ' séparément'}
          onclick={() => loadRecipe(node.id, { quantity: node.missing, returnKey, nodePath: path })}>Ouvrir la recette séparément</button>
      {:else if canExpand}
        <button type="button" aria-expanded={branch?.open ?? false}
          aria-disabled={branch?.busy || branch?.unavailable || (recipeStale && !branch?.children)}
          aria-label={(branch?.open ? 'Replier la recette de ' : 'Déplier la recette de ') + node.name}
          onclick={(event) => toggleRecipeBranch(node, path, ancestors, event.currentTarget)}>
          {branch?.open ? 'Replier la recette' : 'Déplier la recette'}
        </button>
        {#if branch?.busy}<small>Recherche de la recette…</small>{/if}
        {#if branch?.status}<p role="status">{branch.status}</p>{/if}
        {#if branch?.open && !expanded.length}<p>Aucun composant visible avec ces filtres.</p>{/if}
      {/if}
    </article>
    {#if node.children.length || expanded.length}
      <ul class="recipe-branches">
        {#each node.children as child}
          {@render recipeNode(child, path, expansionDepth)}
        {/each}
        {#each expanded as child}
          {@render recipeNode(child, expandedPath, expansionDepth + 1)}
        {/each}
      </ul>
    {/if}
  </li>
{/snippet}

{#snippet baroDetails(target, showSummary = false)}
  {@const current = baroCurrentOffer(baroHistory, target.id, baroNow)}
  {@const seen = baroLastSeen(baroHistory, target.id, baroNow)}
  <details ontoggle={(event) => { if (event.currentTarget.open) void showBaro(); }}>
    <summary>Historique chez Baro</summary>
    {#if current}<p>En vente chez Baro · offre observée pendant la visite active, jusqu’au {baroTime.format(current.expiry)}.</p>{/if}
    {#if seen != null}<p>Dernière apparition enregistrée · {baroDate.format(seen)}</p>
    {:else if baroBusy}<p role="status">Recherche dans l’historique de Baro…</p>
    {:else if baroError || baroHistory?.historyWarning || !baroHistory?.history}
      <p role="status">Historique de Baro indisponible.</p>
      <button type="button" onclick={showBaro}>Réessayer</button>
    {:else if !current}<p>Aucune apparition de cet objet dans l’historique disponible.</p>{/if}
  </details>
  {#if showSummary}
    <span class="baro-summary" role="status">
      {#if current}<span class="baro-active">En vente</span>
      {:else if seen != null}Dernière apparition le {baroDate.format(seen)}
      {:else if baroBusy}Chargement…
      {:else if baroError || baroHistory?.historyWarning || !baroHistory?.history}Historique indisponible
      {:else}Aucune apparition enregistrée
      {/if}
    </span>
  {/if}
{/snippet}

<dialog bind:this={dialog} data-sacrifice-detail class:recipe-mode={recipeVisible && !parentDetail} aria-labelledby={parentDetail ? 'sacrifice-parent-title' : 'sacrifice-detail-title'} onclose={onClose} oncancel={cancelDialog}>
  <div class="main-panel">
  <header class="sacrifice-header">
    <div class="sacrifice-image">
      <RelicImage image={item.image} fallback={item.fallback_image} size={recipeVisible ? 40 : 94} />
    </div>
    <div class="sacrifice-identity">
      <div class="sacrifice-title-row">
        <h2 id="sacrifice-detail-title">{item.name}</h2>
        <div class="sacrifice-header-actions">
          {#if !parentDetail}
            {#if !selectedComponent}
              <button class="header-button recipe-button" type="button" bind:this={recipeToggle}
                aria-disabled={!recipeTree && (recipeBusy || !stockFresh)}
                aria-expanded={recipeVisible} aria-controls={recipeTree ? 'sacrifice-recipe-content' : undefined}
                onclick={toggleRecipeVisibility}>{recipeVisible ? 'Revenir aux détails' : 'Afficher l’arbre de fabrication'}</button>
            {/if}
            <button type="button" class="header-button wiki-button" aria-label="Ouvrir sur le Wiki"
              title="Ouvrir sur le Wiki" onclick={() => openWiki(item)}>
              <svg viewBox="0 0 16 16" width="14" height="14" fill="currentColor" aria-hidden="true">
                <path d="M9 2h5v5l-1.8-1.8L9 8.4 7.6 7l3.2-3.2L9 2zM4 4h3v1.5H4v7h7V9.5h1.5V13a.5.5 0 0 1-.5.5H3.5A.5.5 0 0 1 3 13V4.5A.5.5 0 0 1 3.5 4H4z" />
              </svg>
              Wiki
            </button>
          {/if}
          <form method="dialog">
            <!-- svelte-ignore a11y_autofocus (A native modal starts on its close control.) -->
            <button class="header-button close-button" aria-label="Fermer" title="Fermer" autofocus>×</button>
          </form>
        </div>
      </div>
      {#if !parentDetail && showItemDetails}
        {#if itemPreview?.detail}
          <div class="sacrifice-tags">
            {#if itemPreview.detail.prime}<span class="prime">Prime</span>{/if}
            {#if itemPreview.detail.vaulted}<span class="vaulted">En voûte</span>{/if}
            {#if itemPreview.detail.mastered && stockFresh && itemPreview.revision === inventoryRevision}
              <span class="mastered">Maîtrisé</span>
            {/if}
            {#if itemPreview.detail.category}<small>{itemPreview.detail.category}</small>{/if}
          </div>
        {/if}
        <div class="sacrifice-meta">{@render baroDetails(item, true)}</div>
        {#if itemPreview?.detail?.description}
          <p class="sacrifice-description">{itemPreview.detail.description}</p>
        {/if}
      {/if}
    </div>
  </header>

  {#if parentDetail}
    {@const parent = parentDetail.parent}
    <section class="sacrifice-body" aria-labelledby="sacrifice-parent-title">
      <button type="button" onclick={closeParent}>Revenir à la fiche précédente</button>
      <h2 id="sacrifice-parent-title" tabindex="-1" bind:this={parentHeading}>{parent.name}</h2>
      {@render acquisitionList(parent, acquisition[parent.id])}
      {@render baroDetails(parent)}
      <button type="button" onclick={() => openWiki(parent)}>Ouvrir cet objet sur le Wiki</button>
    </section>
  {/if}
  <div class="sacrifice-body" hidden={parentDetail !== null} inert={parentDetail !== null}>
  <div hidden={!showItemDetails}>
    {#if !stockFresh}<p role="status">Quantités du sacrifice à confirmer avec un inventaire récent.</p>{/if}

    {#if componentRecipes.length}
      <section aria-labelledby="sacrifice-components-title">
        <h3 id="sacrifice-components-title">Composants</h3>
        {#if item.count > 1}<p class="components-note">Quantités pour une fabrication.</p>{/if}
        {#each componentRecipes as recipe (recipe.blueprint)}
          {#if componentRecipes.length > 1}<h4>{recipe.blueprint_name}</h4>{/if}
          <div class="component-list">
            {#each recipe.materials as material (material.id)}
              {@const available = stockFresh && itemPreview.revision === inventoryRevision ? material.available : null}
              {@const covered = available != null && BigInt(available) >= BigInt(material.needed)}
              <button type="button" aria-pressed={part === material}
                onclick={(event) => selectPart(recipe, material, event.currentTarget)}>
                <span>{material.name}</span>
                <span class="part-count" class:covered class:missing={available != null && BigInt(available) === 0n}
                  class:partial={available != null && !covered && BigInt(available) > 0n}
                  title={available == null ? 'Quantité disponible inconnue' : undefined}>
                  {available == null ? '—' : treeAmount(available)}/{treeAmount(material.needed)}
                </span>
              </button>
            {/each}
          </div>
        {/each}
      </section>
    {/if}

    <dl class="sacrifice-quantity" aria-label="Quantités du sacrifice">
      <div><dt>En stock</dt><dd>{amount.format(item.owned)}</dd></div>
      <div><dt>Nécessaire</dt><dd>{amount.format(item.count)}</dd></div>
      <div><dt>Manquant</dt><dd>{amount.format(missing)}</dd></div>
    </dl>
    <SyndicateReservations {item} {inventoryRevision} {stockFresh} {recipeProtection} />

    <h3>Sources d’acquisition</h3>
    {@render acquisitionList(item, acquisition[item.id])}
    {#if parents[item.id]}
      <button type="button" onclick={(event) => openParent(parents[item.id], event.currentTarget)}>
        Objet parent · {parents[item.id].name}
      </button>
    {/if}
  </div>
  {#if recipeStale && !showItemDetails}
    <p role="status">Les quantités de cet arbre proviennent d’un instantané précédent.</p>
    <button type="button" aria-disabled={!stockFresh || recipeBusy} onclick={recalculateRecipe}>Recalculer l’arbre de fabrication</button>
  {/if}
  {#if selectedComponent}
    {@const node = selectedComponent.node}
    <section aria-labelledby="sacrifice-component-title">
      <button type="button" onclick={backToRecipe}>Revenir à l’arbre de fabrication</button>
      <h4 id="sacrifice-component-title" tabindex="-1" bind:this={componentHeading}>{node.name}</h4>
      <p>{treeAmount(node.needed)} requis · {treeAmount(node.owned)} en stock · {treeAmount(node.missing)} manquant(s)</p>
      {@render acquisitionList(node, acquisition[node.id])}
      {#if parents[node.id]}
        <button type="button" onclick={(event) => openParent(parents[node.id], event.currentTarget)}>
          Objet parent · {parents[node.id].name}
        </button>
      {/if}
      {@render baroDetails(node)}
      {#if node.recipe_product_id}
        <button type="button" bind:this={componentRecipeButton} aria-disabled={recipeBusy || recipeStale}
          onclick={() => loadRecipe(node.id, { component: selectedComponent, quantity: node.needed })}>Afficher la recette du composant</button>
        {#if selectedComponent.recipeStatus}<p role="status">{selectedComponent.recipeStatus}</p>{/if}
      {/if}
      <button type="button" onclick={() => navigate(onSources, node)}>Ouvrir les sources dans l’onglet Wiki</button>
      <button type="button" onclick={() => openWiki(node)}>Ouvrir ce composant sur le Wiki</button>
      {@render marketPrice(node, prices[node.id])}
    </section>
  {/if}
  {#if recipeVisible && !selectedComponent && recipeHistory.length}
    <button type="button" aria-disabled={recipeBusy} onclick={previousRecipe}>Revenir à la recette précédente</button>
  {/if}
  {#if recipeTree}
    <section id="sacrifice-recipe-content" class="recipe-content" aria-labelledby="sacrifice-recipe-title"
      hidden={!recipeVisible || selectedComponent !== null}>
      <h3 id="sacrifice-recipe-title">Arbre de fabrication</h3>
      <h4 tabindex="-1" bind:this={recipeHeading}>{recipeTree.root.name}</h4>
      {#if recipeTree.requested_is_blueprint}
        <p>Ce schéma permet de fabriquer {recipeTree.root.name}.{recipeHistory.length
          ? '' : ' Le sacrifice demande le schéma lui-même.'}</p>
      {/if}
      <div class="recipe-canvas">
        <SyndicateRecipeViewport bind:this={recipeViewport}>
          {#snippet filters()}
            <div class="recipe-filters">
              <label>Masquer les branches complètes
                <input type="checkbox" role="switch" bind:checked={hideCompleted} onchange={() => fitRecipe()} />
              </label>
              <label>Masquer les schémas
                <input type="checkbox" role="switch" bind:checked={hideBlueprints} onchange={() => fitRecipe()} />
              </label>
            </div>
          {/snippet}
          {#if recipeTree.used_for?.length}
            <section class="recipe-uses" aria-label="Utilisé pour fabriquer">
              <h5>Utilisé pour fabriquer</h5>
              <ul class="recipe-consumers">
                {#each recipeTree.used_for as consumer (consumer.id)}
                  {@const returnKey = 'consumer:' + consumer.id}
                  <li><button type="button" aria-disabled={recipeBusy || recipeStale} use:rememberRecipeButton={returnKey}
                    onclick={() => loadRecipe(consumer.id, { returnKey })}>
                    <RelicImage image={consumer.image} fallback={consumer.fallback_image} size={42} />
                    {consumer.name}
                  </button></li>
                {/each}
              </ul>
            </section>
          {/if}
          {#if visibleRecipe}
            <ul class="recipe-root">{@render recipeNode(visibleRecipe)}</ul>
          {:else}
            <p>Aucune branche visible avec ces filtres.</p>
          {/if}
        </SyndicateRecipeViewport>
      </div>
      <footer class="recipe-summary">
        <h4>Récapitulatif de fabrication</h4>
        <div class="recipe-summary-layout">
          <!-- svelte-ignore a11y_no_noninteractive_tabindex (The scroll area must work from the keyboard.) -->
          <div class="recipe-summary-needs" role="region" aria-label="Schémas et ressources manquants" tabindex="0">
            {#each [['Schémas manquants', recipeSummary.blueprints], ['Ressources manquantes', recipeSummary.materials]] as [label, rows] (label)}
              <h5>{label}</h5>
              {#if rows.length}
                <ul>
                  {#each rows as row (row.id)}
                    <li>{row.name} · {treeAmount(row.owned)} / {treeAmount(row.needed)}</li>
                  {/each}
                </ul>
              {:else}
                <p>Aucun manque</p>
              {/if}
            {/each}
          </div>
          <dl>
            <div><dt>Coût total</dt><dd>{recipeSummary.credits == null ? 'Inconnu' : treeAmount(recipeSummary.credits) + ' crédits'}</dd></div>
            <div><dt>Durée minimale estimée</dt><dd>{recipeSummary.minSeconds == null ? 'Durée inconnue' : foundryDuration(recipeSummary.minSeconds)}</dd></div>
            <div><dt>Durée estimée avec branches successives</dt><dd>{recipeSummary.maxSeconds == null ? 'Durée inconnue' : foundryDuration(recipeSummary.maxSeconds)}</dd></div>
          </dl>
        </div>
      </footer>
    </section>
  {/if}
  {#if recipeBusy}<p>Recherche de la recette…</p>{/if}
  <p class="recipe-status" role="status">{recipeStatus}</p>
  {#if showItemDetails}
    {@render marketPrice(item, prices[item.id])}
    {#if acquisition[item.id]?.rows?.length}
      <footer><button type="button" onclick={() => navigate(onSources)}>Consulter les sources dans l’onglet Wiki</button></footer>
    {/if}
  {/if}
  </div>
  {#if wikiError}<p class="notice wiki-error" role="alert">{wikiError}</p>{/if}
  </div>
  {#if part && !parentDetail}
    {#key part.id}
      {@const owned = stockFresh && itemPreview.revision === inventoryRevision ? part.available : null}
      <section class="part-panel" aria-labelledby="part-title">
        <div class="part-actions">
          <button type="button" class="header-button" onclick={() => openWiki(part)}>Wiki</button>
          <button type="button" class="header-button close-button" aria-label="Fermer la fiche du composant" onclick={closePart}>×</button>
        </div>
        <header class="sacrifice-header">
          {#if part.image || part.fallback_image}
            <div class="sacrifice-image">
              <RelicImage image={part.image} fallback={part.fallback_image} size={94} />
            </div>
          {/if}
          <div class="sacrifice-identity">
            <h2 id="part-title">{part.name}</h2>
            <p>{item.name}</p>
            <p>En stock · {owned == null ? '—' : treeAmount(owned)}/{treeAmount(part.needed)}</p>
          </div>
        </header>
        <div class="sacrifice-body">
          <h3>{acquisition[part.id]?.blueprint ? 'Sources du schéma' : 'Sources d’acquisition'}</h3>
          {@render acquisitionList(part, acquisition[part.id])}
          {@render marketPrice(part, prices[part.id])}
        </div>
      </section>
    {/key}
  {/if}
</dialog>

{#if detailedSource}
  <RelicDetail relic={detailedSource.relic} grades={refinementLabels} initialGrade={detailedSource.grade}
    initialSquad={1} {quoteFor} {quoteBusy} {quoteIssue}
    onLoadQuotes={(drops, force) => onLoadRelicQuotes(detailedSource.relic, drops, force)}
    onSources={(item) => navigate(onSources, item)} onMarket={(item) => navigate(onMarket, item)}
    onClose={closeDetailedSource} />
{/if}

<style>
  dialog {
    inline-size: min(620px, 90vw);
    max-block-size: 85vh;
    overflow-y: auto;
    color: inherit;
    background: var(--panel);
    border: 1px solid var(--border);
    border-radius: .78rem;
    padding: 0;
  }
  dialog.recipe-mode { inline-size: min(1100px, 90vw); }
  dialog:modal { overscroll-behavior: contain; }
  dialog::backdrop { background: rgb(6 10 18 / 60%); overflow: hidden; overscroll-behavior: contain; }
  .sacrifice-header { align-items: flex-start; gap: .85rem; padding: 1rem 1rem 0; }
  .sacrifice-image {
    display: grid;
    flex: none;
    place-items: center;
    inline-size: min(108px, 24%);
    aspect-ratio: 1;
    background: var(--control);
    border-radius: .62rem;
  }
  .recipe-mode .sacrifice-header {
    align-items: center;
    padding-block: .5rem;
    border-block-end: 1px solid var(--border);
  }
  .recipe-mode .sacrifice-image { inline-size: 2.5rem; }
  .sacrifice-image :global(img) { max-inline-size: 87%; max-block-size: 87%; }
  .sacrifice-identity { flex: 1; min-inline-size: 0; }
  .sacrifice-title-row, .sacrifice-header-actions, .detail-title {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: .5rem;
  }
  .sacrifice-header-actions { gap: .2rem; margin-inline-start: auto; }
  h2 {
    margin: 0;
    font: 700 1.4rem/1.25 var(--electron-display);
    overflow-wrap: anywhere;
  }
  .header-button {
    display: inline-flex;
    align-items: center;
    gap: .3rem;
    block-size: 2rem;
    padding: 0 .5rem;
    border: 0;
    border-radius: .42rem;
    background: transparent;
    color: var(--muted);
    font: .75rem var(--electron-display);
  }
  .header-button:hover { background: var(--control); color: inherit; }
  .recipe-button {
    block-size: auto;
    min-block-size: 1.45rem;
    border: 1px solid var(--border);
    border-radius: .25rem;
    font-family: inherit;
  }
  .recipe-button[aria-expanded=true] { border-color: var(--accent); color: var(--accent); }
  .recipe-button[aria-disabled=true] { opacity: .5; cursor: not-allowed; }
  .close-button { font-size: 1.5rem; line-height: 1; }
  .sacrifice-tags, .sacrifice-meta { display: flex; flex-wrap: wrap; align-items: baseline; gap: .35rem; }
  .sacrifice-tags:not(:empty) { margin-block-start: .3rem; }
  .sacrifice-tags { font: 600 .64rem/1.5 var(--electron-display); letter-spacing: .03em; }
  .sacrifice-tags span {
    padding: .14rem .4rem;
    border-radius: .28rem;
    background: color-mix(in srgb, currentColor 12%, transparent);
    text-transform: uppercase;
  }
  .sacrifice-tags small { font-size: inherit; color: var(--muted); }
  .sacrifice-tags .prime { color: var(--accent); }
  .sacrifice-tags .vaulted { color: var(--electron-danger); }
  .sacrifice-tags .mastered, .baro-active { color: var(--success); }
  .sacrifice-meta { margin-block-start: .45rem; color: var(--muted); font-size: .82rem; }
  .sacrifice-meta :global(summary) { cursor: pointer; }
  .sacrifice-meta:has(:global(details[open])) .baro-summary { display: none; }
  .sacrifice-description { margin-block: .3rem 0; font-size: .82rem; line-height: 1.35; }
  .sacrifice-body, .wiki-error { padding: .8rem 1rem 1rem; }
  .sacrifice-body h3 {
    margin-block: .7rem .42rem;
    font: 600 .95rem/1.5 var(--electron-display);
    letter-spacing: .03em;
  }
  .sacrifice-quantity { margin: .7rem 0; font-size: .82rem; }
  .sacrifice-quantity dd { font-variant-numeric: tabular-nums; }
  .components-note { font-size: .82rem; }
  .component-list { display: block; margin: 0; }
  .component-list > button {
    width: 100%;
    background: transparent;
    color: inherit;
    font: inherit;
    text-align: start;
    padding-inline: .25rem;
    border: 0;
    border-radius: 0;
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    gap: .5rem;
    padding-block: .35rem;
    border-block-end: 1px dashed var(--border);
  }
  .component-list > button:last-child { border-block-end: 0; }
  .component-list > button:hover { background: var(--control); }
  .component-list > button[aria-pressed=true] { background: var(--selected); }
  .main-panel { display: contents; }
  dialog[open]:has(> .part-panel) {
    display: flex;
    inline-size: min(1020px, 90vw);
    overflow: hidden;
  }
  dialog:has(> .part-panel) .main-panel {
    display: block;
    flex: 1 1 620px;
    min-inline-size: 0;
    overflow: auto;
  }
  .part-panel {
    flex: 1 1 400px;
    min-inline-size: 0;
    overflow: auto;
    border-inline-start: 1px solid var(--border);
    overflow-wrap: anywhere;
  }
  .part-actions { display: flex; justify-content: flex-end; gap: .35rem; padding: .7rem .75rem 0; }
  .part-panel .sacrifice-header { padding-block-start: .4rem; }
  .part-panel p { margin: .25rem 0 0; color: var(--muted); font-size: .85rem; }
  @media (max-width: 720px) {
    dialog[open]:has(> .part-panel) { flex-direction: column; block-size: 85vh; }
    dialog:has(> .part-panel) .main-panel, .part-panel { flex: 1; min-block-size: 0; }
    .part-panel { border-inline-start: 0; border-block-start: 1px solid var(--border); }
  }
  .component-list .part-count { white-space: nowrap; font-variant-numeric: tabular-nums; color: var(--muted); }
  .component-list .partial { color: var(--warning); }
  .component-list .covered { color: var(--success); }
  .component-list .missing { color: var(--electron-danger); }
  footer { margin-block-start: .6rem; }
  dl { display: flex; flex-wrap: wrap; gap: .5rem 1.4rem; }
  dt, .sources span { color: var(--muted); }
  dd { margin: 0; }
  .sources { padding: 0; list-style: none; }
  .sources li { display: flex; flex-wrap: wrap; align-items: baseline; gap: .25rem .6rem;
    border-block-start: 1px solid var(--border); padding-block: .4rem; }
  .relic-source { inline-size: 100%; }
  .relic-source summary { cursor: pointer; }
  .relic-source summary span { margin-inline-start: .6rem; }
  dialog.recipe-mode[open]:has(.recipe-content:not([hidden])) {
    display: flex;
    flex-direction: column;
    block-size: min(45rem, 85dvh);
  }
  dialog.recipe-mode:has(.recipe-content:not([hidden])) .sacrifice-header { flex: none; }
  .sacrifice-body:has(.recipe-content:not([hidden])),
  .recipe-content:not([hidden]),
  .recipe-canvas {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-block-size: 0;
  }
  .recipe-content { container-type: inline-size; }
  .recipe-content > h3, .recipe-content > h4 { flex: none; margin-block: .2rem; }
  .recipe-filters, .recipe-summary { flex: none; }
  .recipe-canvas { min-block-size: 8rem; }
  .recipe-status:empty { margin: 0; }
  .recipe-summary {
    margin-block-start: .5rem;
    padding-block-start: .45rem;
    border-block-start: 1px solid var(--border);
    font-size: .75rem;
  }
  .recipe-summary h4 { margin: 0 0 .25rem; }
  .recipe-summary h5, .recipe-summary p, .recipe-summary ul, .recipe-summary dl { margin: 0; }
  .recipe-summary h5:not(:first-child) { margin-block-start: .3rem; }
  .recipe-summary ul { padding: 0; list-style: none; }
  .recipe-summary-layout { display: grid; gap: .4rem 1rem; }
  .recipe-summary-needs {
    max-block-size: min(8rem, 22dvh);
    overflow: auto;
    overscroll-behavior: contain;
    padding-inline-end: .25rem;
  }
  .recipe-summary dl { display: grid; gap: .25rem; }
  .recipe-summary dl > div {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    gap: .35rem;
  }
  .recipe-summary dd { flex: none; }
  @container (min-width: 39rem) {
    .recipe-summary-layout { grid-template-columns: minmax(0, 1fr) minmax(0, 19rem); align-items: end; }
  }
  .recipe-root, .recipe-branches { margin: 0; padding: 0; list-style: none; }
  .recipe-node { position: relative; display: flex; flex-direction: column; align-items: center; }
  .recipe-card {
    display: flex;
    flex-direction: column;
    inline-size: 7.5rem;
    margin-inline: .35rem;
    border: 1px solid var(--border);
    border-radius: .55rem;
    background: var(--control);
    text-align: center;
    font-size: .75rem;
  }
  .recipe-card.covered { border-color: color-mix(in srgb, var(--success, #4caf74) 55%, var(--border)); }
  .recipe-card-face {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: .2rem;
    inline-size: 100%;
    padding: .35rem;
    font-size: inherit;
    overflow-wrap: anywhere;
  }
  button.recipe-card-face { background: transparent; border: 0; color: inherit; }
  button.recipe-card-face:hover { background: var(--panel); }
  .recipe-card p { margin: 0; padding: .2rem .35rem; color: var(--muted); }
  .recipe-card > button { white-space: normal; font-size: inherit; }
  .recipe-card-image { display: grid; place-items: center; inline-size: 3rem; block-size: 3rem; }
  .recipe-branches { position: relative; display: flex; align-items: flex-start; padding-block-start: .8rem; }
  .recipe-branches::before, .recipe-branches > .recipe-node::after {
    content: "";
    position: absolute;
    inset-inline-start: 50%;
    inset-block-start: 0;
    inline-size: 1px;
    block-size: .8rem;
    background: var(--border);
  }
  .recipe-branches > .recipe-node { padding-block-start: .8rem; }
  .recipe-branches > .recipe-node:not(:only-child)::before {
    content: "";
    position: absolute;
    inset: 0 0 auto;
    border-block-start: 1px solid var(--border);
  }
  .recipe-branches > .recipe-node:first-child::before { inset-inline-start: 50%; }
  .recipe-branches > .recipe-node:last-child::before { inset-inline-end: 50%; }
  .recipe-filters { display: flex; flex-wrap: wrap; gap: .3rem .9rem; }
  .recipe-filters label {
    display: inline-flex;
    gap: .4rem;
    align-items: center;
    min-block-size: 1.8rem;
    font-size: .75rem;
    cursor: pointer;
  }
  .recipe-filters input {
    appearance: none;
    display: inline-flex;
    align-items: center;
    inline-size: 2.25rem;
    block-size: 1.125rem;
    padding: .125rem;
    margin: 0;
    border: 1px solid var(--border);
    border-radius: 999px;
    background: var(--control);
    cursor: inherit;
  }
  .recipe-filters input::before {
    content: "";
    inline-size: .75rem;
    block-size: .75rem;
    border-radius: 50%;
    background: currentColor;
  }
  .recipe-filters input:checked { justify-content: flex-end; background: var(--accent); color: var(--bg-deep, #0c1018); }
  .recipe-filters input:focus-visible { outline: 2px solid CanvasText; outline-offset: 2px; }
  @media (forced-colors: active) {
    .recipe-filters input { appearance: auto; inline-size: auto; }
    .recipe-filters input::before { content: none; }
  }
  .recipe-uses { text-align: center; }
  .recipe-uses h5 { margin: 0 0 .45rem; }
  .recipe-consumers {
    display: flex;
    justify-content: center;
    flex-wrap: wrap;
    max-inline-size: 42rem;
    gap: .45rem;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .recipe-consumers button {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: .2rem;
    inline-size: 4.5rem;
    padding: .35rem;
    white-space: normal;
    overflow-wrap: anywhere;
    font-size: .75rem;
  }
  [role="status"]:empty { margin: 0; }
</style>
