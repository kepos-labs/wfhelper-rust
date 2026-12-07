<script>
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import RelicImage from './RelicImage.svelte';
  import SegmentedControl from './SegmentedControl.svelte';
  import SyndicateSacrificeDetail from './SyndicateSacrificeDetail.svelte';
  import { dailyPools, estimateAdditionalDays } from './syndicatePools.js';
  import { excludeFoundryClaims } from './syndicateSettings.js';
  import { resolveSacrificeStock } from './syndicateSacrificeStock.js';

  let { onSources, onMarket, lookupLoadedRelic, quoteFor, quoteBusy, quoteIssue, onLoadRelicQuotes } = $props();

  const count = new Intl.NumberFormat('fr-FR');
  const date = new Intl.DateTimeFormat('fr-FR', { dateStyle: 'short', timeStyle: 'medium' });
  const categories = ['Tous', 'Syndicats', 'Mondes ouverts', 'Autres'];
  const categoryOptions = categories.map((label) => [label, label]);
  const groups = [
    { id: 'factions', kind: 'Syndicats', title: 'Syndicats de faction' },
    { id: 'open-worlds', kind: 'Mondes ouverts', title: 'Mondes ouverts' },
    { id: 'other', kind: 'Autres', title: 'Autres syndicats' },
  ];
  let data = $state.raw(null);
  let noInventory = $state(false);
  let busy = $state(false);
  let refreshing = false;
  let error = $state('');
  let category = $state(categories[0]);
  let query = $state('');
  const goalKey = 'wfhelper-rust:syndicate-goals';
  let targets = $state({});
  let planTitle = $state(null);
  let wikiError = $state('');
  let selectedSacrifice = $state.raw(null);
  let protectedItemId = $state(null);
  let baroRequest;
  function loadBaroHistory() {
    baroRequest ??= invoke('baro_catalog', { reload: false }).then(result => {
      if (!result.history) baroRequest = null;
      return result;
    }, reason => {
      baroRequest = null;
      throw reason;
    });
    return baroRequest;
  }
  const rows = $derived((data?.rows ?? []).filter((row) =>
    (category === 'Tous' || row.kind === category) && row.name.toLowerCase().includes(query.trim().toLowerCase())));
  const visibleGroups = $derived(groups
    .map((group) => ({ ...group, cards: rows.filter((row) => row.kind === group.kind) }))
    .filter((group) => group.cards.length > 0));
  const pools = $derived(data ? dailyPools(data.rows, data.cap) : []);
  const poolsById = $derived(new Map(pools.map((pool) => [pool.id, pool])));
  const plans = $derived((data?.rows ?? []).flatMap((row) => {
    const target = targets[row.tag];
    if (target == null || !row.steps.some((step) => step.level === target)) return [];
    return [{ row, target, steps: row.steps.filter((step) => step.level <= target) }];
  }));
  const plansByTag = $derived(new Map(plans.map((plan) => [plan.row.tag, plan])));
  const totals = $derived.by(() => {
    let credits = 0;
    const items = new Map();
    const goalPools = new Map();
    const conflicts = new Map();
    for (const { row, steps } of plans) {
      const pool = goalPools.get(row.dailyBin) ?? { id: row.dailyBin, names: [], standing: 0 };
      pool.names.push(row.name);
      for (const step of steps) {
        credits += step.credits;
        pool.standing += step.standing;
        for (const item of step.items) {
          const previous = items.get(item.id);
          items.set(item.id, { ...item, count: item.count + (previous?.count ?? 0) });
        }
      }
      goalPools.set(row.dailyBin, pool);
      for (const { row: other } of plans) {
        if (row.opposed.includes(other.tag)) {
          conflicts.set([row.tag, other.tag].sort().join('|'), [row.name, other.name].sort().join(' · '));
        }
      }
    }
    return { credits, conflicts: [...conflicts.values()], pools: [...goalPools.values()],
      items: [...items.values()].sort((a, b) => missing(b) - missing(a) || a.name.localeCompare(b.name, 'fr')) };
  });

  const missing = (item) => Math.max(0, item.count - item.owned);
  const sacrifice = $derived(selectedSacrifice
    ? resolveSacrificeStock(selectedSacrifice, data, totals.items, Boolean(error || noInventory)) : null);
  const dayCount = (days) => `${count.format(days)} j après aujourd’hui`;
  function estimate(standing, remaining) {
    const range = estimateAdditionalDays(standing, remaining, data.cap);
    if (!range) return 'Estimation indisponible';
    const [min, max] = range;
    if (max === 0) return 'Aujourd’hui';
    if (min === max) return dayCount(max);
    return min === 0 ? `Aujourd’hui à ${dayCount(max)}`
      : `${count.format(min)} à ${dayCount(max)}`;
  }
  function choose(tag, level) {
    if (targets[tag] === level) delete targets[tag];
    else targets[tag] = level;
    saveGoals();
  }
  async function openWiki(page) {
    wikiError = '';
    try { await invoke('wiki_open_page', { page }); }
    catch (problem) { wikiError = String(problem); }
  }
  function saveGoals() {
    try { localStorage.setItem(goalKey, JSON.stringify(targets)); } catch {}
  }
  async function refresh(silent = false) {
    if (refreshing) return;
    refreshing = true;
    busy = !silent;
    try {
      const sacrificeId = selectedSacrifice?.item.id;
      data = await invoke('syndicate_snapshot', { excludePending: excludeFoundryClaims(), sacrificeId });
      protectedItemId = sacrificeId;
      noInventory = false;
      error = data.warning ?? '';
    } catch (problem) {
      try {
        const source = await invoke('inventory_source');
        noInventory = source.disabled || source.last_import == null;
      } catch {
        noInventory = false;
      }
      if (noInventory) data = null;
      error = String(problem);
    }
    finally {
      busy = false;
      refreshing = false;
    }
  }
  onMount(() => {
    try {
      const stored = JSON.parse(localStorage.getItem(goalKey) ?? '{}');
      if (stored && typeof stored === 'object' && !Array.isArray(stored)) targets = stored;
    } catch {}
    refresh();
    const timer = setInterval(() => {
      if (!document.hidden) refresh(true);
    }, 15000);
    return () => clearInterval(timer);
  });
</script>

{#snippet sacrificeItem(item, tag = null, level = null)}
  <li class:shortage={missing(item) > 0}>
    <button class="sacrifice-source" type="button" aria-label={item.name + ' · fiche de sacrifice'}
      onclick={() => { selectedSacrifice = { item, tag, level }; refresh(true); }}>
      <RelicImage image={item.image} fallback={item.fallback_image} size={24} />
      {item.name}
    </button>
    <span class="sacrifice-stock">{count.format(item.owned)} / {count.format(item.count)} en stock{missing(item) ? ' · ' + count.format(missing(item)) + ' manquant(s)' : ''}</span>
  </li>
{/snippet}

<header class="syndicate-page-heading">
  <div><h1>Syndicats</h1>
    {#if data?.source}<p>Inventaire du {date.format(data.source * 1000)}</p>{/if}
  </div>
  <div class="syndicate-actions">
    <button type="button" onclick={() => refresh()} disabled={busy}>Actualiser</button>
    <button type="button" disabled={!Object.keys(targets).length}
      onclick={() => { targets = {}; saveGoals(); }}>Effacer les objectifs</button>
  </div>
</header>
{#if noInventory}
  <p role="status">Charge un inventaire depuis Réglages pour voir tes rangs de syndicat.</p>
{:else if error}
  <p class="notice" role="status">{error}</p>
{:else if !data && busy}
  <p role="status">Chargement des syndicats…</p>
{/if}
{#if data}
  <details class="daily-pools" open>
    <summary>Plafonds quotidiens · {data.cap == null ? 'plafond inconnu' : count.format(data.cap) + ' points par réserve'}</summary>
    <div class="daily-grid">
      {#each pools as pool (pool.id)}
        <section>
          <strong id={'pool-title-' + pool.id}>{pool.names.length > 1 ? 'Syndicats de faction' : pool.names[0]}</strong>
          {#if pool.remaining === null}
            <p>Solde quotidien inconnu</p>
          {:else}
            <p>
              {#if pool.remaining === 0}Aucun point disponible
              {:else}{count.format(pool.remaining)} points disponibles{/if}
            </p>
            {#if pool.used !== null}
              <progress aria-labelledby={'pool-title-' + pool.id}
                aria-valuetext={`${count.format(pool.used)} points utilisés sur ${count.format(data.cap)}`}
                max={data.cap} value={pool.used}></progress>
            {/if}
          {/if}
          {#if pool.names.length > 1}<p>{pool.names.join(', ')}</p>{/if}
        </section>
      {/each}
    </div>
  </details>
<div class="syndicate-filters">
  <SegmentedControl label="Catégories de syndicat" value={category} options={categoryOptions}
    onChange={(value) => { category = value; }} />
  <label>Recherche <input type="search" bind:value={query}></label>
  {#if plans.length}
    <button class="syndicate-plan-link" type="button" onclick={() => planTitle?.focus()}>Voir le coût total</button>
  {/if}
</div>
{#if wikiError}<p class="notice" role="alert">{wikiError}</p>{/if}
{#if !rows.length}<p>Aucun syndicat pour ces filtres.</p>{/if}
<div class="syndicate-layout">
<div class="syndicate-cards">
  {#each visibleGroups as group (group.id)}
    <section class="syndicate-group" aria-labelledby={'syndicate-group-' + group.id}>
      <h2 id={'syndicate-group-' + group.id}>{group.title}</h2>
      {#each group.cards as row (row.tag)}
        {@render syndicateCard(row)}
      {/each}
    </section>
  {/each}
</div>
{#snippet syndicateCard(row)}
    {@const plan = plansByTag.get(row.tag)}
    {@const daily = poolsById.get(row.dailyBin)?.remaining}
    <article>
      <header class="syndicate-heading">
        <div class="syndicate-identity">
          <h3>{row.name}</h3>
          <p>
            {#if row.standing == null}Rang et réputation inconnus
            {:else}
              Rang {row.level}{row.title ? ' · ' + row.title : ''}
              <span class="standing-points">{count.format(row.standing)} points</span>
            {/if}
          </p>
        </div>
        {#if daily != null}
          <p class="daily-balance">{daily === 0 ? 'Plus de points aujourd’hui' : count.format(daily) + ' points disponibles aujourd’hui'}</p>
        {/if}
        {#if row.wikiPage}<button type="button" aria-label={'Wiki · ' + row.name}
          onclick={() => openWiki(row.wikiPage)}>Wiki</button>{/if}
      </header>
      {#if row.standing != null && row.next != null}
        <div class="rank-progress">
          <progress aria-label={'Progression de ' + row.name} max="100" value={row.progress}></progress>
          <p>{count.format(row.remaining)} points jusqu’au rang {row.next}</p>
        </div>
      {:else if row.standing != null}
        <p class="max-rank">Dernier palier</p>
      {/if}
      {#if row.steps.some((step) => step.level > 0)}
        <fieldset class="syndicate-targets">
          <legend>Rang visé</legend>
          <div class="syndicate-actions">
            {#each row.steps.filter((step) => step.level > 0) as step (step.level)}
              <button type="button" aria-pressed={plan?.target === step.level}
                title={step.title ?? undefined} onclick={() => choose(row.tag, step.level)}>Rang {step.level}</button>
            {/each}
          </div>
        </fieldset>
      {/if}
      {#if plan}
        <ol class="syndicate-steps">
          {#each plan.steps as step (step.level)}
            <li>
              <strong>Rang {step.level}{step.title ? ' · ' + step.title : step.level === 0 ? ' · Neutre' : ''}</strong>
              <p>{count.format(step.standing)} points
                {#if step.credits} · {count.format(step.credits)} crédits
                  {#if data.credits != null && data.credits < step.credits}
                    · {count.format(step.credits - data.credits)} crédit(s) manquant(s)
                  {/if}
                {/if}
                {#if step.initiation} · Adhésion comprise{/if}
              </p>
              {#if step.items.length}
                <ul class="syndicate-items sacrifice-tiles">
                  {#each step.items as item (item.id)}
                    {@render sacrificeItem(item, row.tag, step.level)}
                  {/each}
                </ul>
              {/if}
            </li>
          {/each}
        </ol>
      {/if}
    </article>
{/snippet}
<section class="syndicate-plan" aria-labelledby="syndicate-plan-title">
  <h2 id="syndicate-plan-title" bind:this={planTitle} tabindex="-1">Coûts des rangs visés</h2>
  {#if plans.length}
    <p>{count.format(totals.credits)} crédits
      {#if data.credits != null} · {count.format(Math.max(0, totals.credits - data.credits))} manquant(s){/if}</p>
    {#each totals.pools as pool (pool.id)}
      {@const remaining = poolsById.get(pool.id)?.remaining ?? null}
      <p>{count.format(pool.standing)} points · {pool.names.join(', ')} · {estimate(pool.standing, remaining)}
        {#if remaining === null} · Solde quotidien inconnu{/if}
      </p>
    {/each}
    {#if totals.conflicts.length}
      <p class="notice">Syndicats opposés dans les objectifs · {totals.conflicts.join(' / ')}</p>
    {/if}
    {#if totals.items.length}
      <ul class="syndicate-items">
        {#each totals.items as item (item.id)}
          {@render sacrificeItem(item)}
        {/each}
      </ul>
    {/if}
  {:else}
    <p>Aucun objectif de rang sélectionné.</p>
  {/if}
</section>
</div>
{/if}

{#if sacrifice}
  <SyndicateSacrificeDetail item={sacrifice.item} stockFresh={sacrifice.fresh} relicStock={data?.relicStock}
    inventoryRevision={data?.revision}
    recipeProtection={protectedItemId === sacrifice.item.id ? data?.sacrificeProtection : null}
    {onSources} {onMarket} {lookupLoadedRelic} {quoteFor} {quoteBusy} {quoteIssue} {onLoadRelicQuotes} {loadBaroHistory}
    onClose={() => { selectedSacrifice = null; }} />
{/if}

<style>
  .syndicate-page-heading { flex-wrap: wrap; }
  .syndicate-actions { display: flex; flex-wrap: wrap; gap: .4rem; }
  .syndicate-filters {
    display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between;
    margin-block: 1.05rem .85rem; padding-block-end: .65rem; border-block-end: 1px solid var(--border); gap: .85rem;
  }
  .syndicate-filters :global(.eras) { margin: 0; }
  .syndicate-filters label { flex: 0 1 17rem; min-inline-size: 0; display: grid; grid-template-columns: max-content minmax(0, 1fr); align-items: center; gap: .6rem; color: var(--muted); font-size: .86rem; }
  .syndicate-filters input { inline-size: 100%; }
  .syndicate-plan-link { color: var(--accent); }
  .syndicate-layout { display: grid; grid-template-areas: "cards" "plan"; gap: 1rem; align-items: start; }
  .syndicate-cards { grid-area: cards; display: grid; gap: 1rem; min-inline-size: 0; }
  .syndicate-group { display: grid; gap: .5rem; }
  .syndicate-group h2 { margin: .15rem 0 0; font-size: .8rem; font-weight: 650; color: var(--muted); text-transform: uppercase; letter-spacing: .06em; }
  .syndicate-cards article {
    display: grid; gap: .55rem; min-inline-size: 0;
    padding: .7rem .85rem; border: 1px solid var(--border); border-radius: .6rem; background: var(--panel);
  }
  .syndicate-heading { flex-wrap: wrap; justify-content: flex-start; align-items: baseline; gap: .25rem .7rem; }
  .syndicate-heading button { padding: .22rem .5rem; font-size: .85rem; }
  .syndicate-identity { display: flex; flex: 1 1 16rem; flex-wrap: wrap; align-items: baseline; gap: .2rem .65rem; }
  .syndicate-heading p, .rank-progress p, .max-rank { margin: 0; font-size: .86rem; }
  .standing-points { margin-inline-start: .4rem; color: var(--accent); font-variant-numeric: tabular-nums; white-space: nowrap; }
  .daily-balance { margin-inline-start: auto; }
  .rank-progress { display: flex; flex-wrap: wrap; align-items: center; gap: .3rem .6rem; }
  .rank-progress progress { flex: 1 0 8rem; min-inline-size: 0; max-inline-size: 100%; block-size: .7rem; accent-color: var(--accent); }
  .syndicate-heading h3, .syndicate-plan h2 { margin: 0; }
  .syndicate-targets { margin: 0; padding: 0; border: 0; min-inline-size: 0; }
  .syndicate-targets legend { margin-block-end: .25rem; color: var(--muted); font-size: .86rem; }
  .syndicate-targets button { padding: .3rem .55rem; }
  .syndicate-steps { margin: 0; padding: 0; list-style: none; display: grid; gap: .45rem; }
  .syndicate-steps > li { border-block-start: 1px solid var(--border); padding-block-start: .55rem; }
  .daily-pools { margin-block: 1rem; padding: .85rem; background: var(--panel); border: 1px solid var(--border); border-radius: .6rem; }
  .daily-pools summary { cursor: pointer; }
  .daily-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 11rem), 1fr)); gap: .65rem; margin-block-start: .8rem; }
  .daily-grid section { border-inline-start: 2px solid var(--border); padding-inline: .65rem; }
  .daily-grid progress { accent-color: var(--accent); inline-size: 100%; }
  .syndicate-plan { grid-area: plan; border: 1px solid var(--border); border-radius: .6rem; padding: 1rem; background: var(--panel); min-inline-size: 0; }
  .syndicate-plan h2 { padding-block-end: .5rem; margin-block-end: .5rem; border-block-end: 1px solid var(--border); font-size: 1.05rem; }
  @media (min-width: 62rem) {
    .syndicate-plan-link { display: none; }
    .syndicate-layout { grid-template-areas: "cards plan"; grid-template-columns: minmax(0, 1fr) minmax(14rem, 19rem); }
    .syndicate-plan { position: sticky; inset-block-start: 1rem; max-block-size: calc(100dvh - 2rem); overflow: auto; scrollbar-gutter: stable; }
  }
  .syndicate-items { display: grid; gap: .3rem .6rem; list-style: none; padding: 0; }
  .sacrifice-tiles { grid-template-columns: repeat(auto-fit, minmax(min(100%, 12rem), 1fr)); }
  .syndicate-items li { display: flex; flex-wrap: wrap; gap: .25rem .4rem; align-items: baseline; min-inline-size: 0; }
  .sacrifice-tiles li { align-content: start; padding: .45rem; border: 1px solid var(--border); border-radius: .45rem; background: var(--reward-card); }
  .sacrifice-source {
    display: inline-flex; gap: .4rem; align-items: center; min-block-size: 24px;
    min-inline-size: 24px; text-align: start; padding: .15rem .3rem; overflow-wrap: anywhere;
    background: transparent; border-color: transparent; color: var(--accent);
  }
  .sacrifice-source:hover { background: var(--control); border-color: var(--border); }
  .sacrifice-stock { color: var(--success); font-size: .85rem; }
  .shortage .sacrifice-stock { color: var(--warning); }
  .syndicate-plan .syndicate-items li { justify-content: space-between; padding-block: .2rem; border-block-end: 1px solid var(--border); }
  .syndicate-items :global(img) { flex-shrink: 0; }
</style>
