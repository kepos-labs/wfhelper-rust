<script>
  import { onMount, tick } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { toFiniteNumber } from '../../config/shared/numeric.ts';
  import RelicImage from './RelicImage.svelte';
  import SyndicateSacrificeDetail from './SyndicateSacrificeDetail.svelte';
  import { dailyPools, estimateAdditionalDays } from './syndicatePools.js';
  import { excludeFoundryClaims } from './syndicateSettings.js';
  import { resolveSacrificeStock } from './syndicateSacrificeStock.js';

  let { onSources, onMarket, lookupLoadedRelic, quoteFor, quoteBusy, quoteIssue, onLoadRelicQuotes } = $props();

  const count = new Intl.NumberFormat('fr-FR');
  const date = new Intl.DateTimeFormat('fr-FR', { dateStyle: 'short', timeStyle: 'medium' });
  const creditsIcon = new URL('../../assets/Bounties/Credits.png', import.meta.url).href;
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
  const goalKey = 'wfhelper-rust:syndicate-goals';
  let targets = $state({});
  let wikiError = $state('');
  let selectedSacrifice = $state.raw(null);
  let sacrificeTrigger;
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
  const visibleGroups = $derived(groups
    .map((group) => ({ ...group, cards: (data?.rows ?? []).filter((row) => row.kind === group.kind) }))
    .filter((group) => group.cards.length > 0));
  const pools = $derived(data ? dailyPools(data.rows, data.cap) : []);
  const poolsById = $derived(new Map(pools.map((pool) => [pool.id, pool])));
  const plans = $derived((data?.rows ?? []).flatMap((row) => {
    const target = targets[row.tag];
    if (target == null || !row.steps.some((step) => step.level === target)) return [];
    return [{ row, target, steps: row.steps.filter((step) => step.level <= target) }];
  }));
  const plansByTag = $derived(new Map(plans.map((plan) => [plan.row.tag, plan])));
  const unresolvedTargets = $derived(Object.keys(targets).filter(tag => {
    const row = data?.rows.find(candidate => candidate.tag === tag);
    return !plansByTag.has(tag) && (row?.level == null || row.level < targets[tag]);
  }));
  const totals = $derived.by(() => {
    let credits = 0;
    const items = new Map();
    const goalPools = new Map();
    const conflicts = new Map();
    for (const { row, steps } of plans) {
      const pool = goalPools.get(row.dailyBin) ?? { id: row.dailyBin, names: [], standing: 0, partial: false };
      pool.names.push(row.name);
      for (const step of steps) {
        credits += step.credits;
        if (step.standing == null) pool.partial = true;
        else pool.standing += step.standing;
        for (const item of step.items) {
          const previous = items.get(item.id);
          items.set(item.id, { ...item, count: item.count + (previous?.count ?? 0) });
        }
      }
      goalPools.set(row.dailyBin, pool);
      for (const { row: other } of plans) {
        if (row.opposed.includes(other.tag)) {
          conflicts.set([row.tag, other.tag].sort().join('|'), [row.name, other.name].sort());
        }
      }
    }
    return { credits, conflicts: [...conflicts.values()], pools: [...goalPools.values()],
      items: [...items.values()].sort((a, b) => missing(b) - missing(a) || a.name.localeCompare(b.name, 'fr')) };
  });

  const missing = (item) => Math.max(0, item.count - item.owned);
  // Match Electron's formatNumber thresholds. Keep the exact amounts in titles and accessible labels.
  function compact(value) {
    if (value >= 999_950) return (value / 1e6).toFixed(1).replace(/\.0$/, '') + 'M';
    if (value >= 10_000) return (value / 1e3).toFixed(1).replace(/\.0$/, '') + 'K';
    return count.format(value);
  }
  const stockCount = (item) => `${compact(item.owned)} / ${compact(item.count)}`;
  const stockLabel = (item) => `${count.format(item.owned)} / ${count.format(item.count)} en stock${missing(item) ? ' · ' + count.format(missing(item)) + ' manquant(s)' : ''}`;
  const sacrifice = $derived(selectedSacrifice
    ? resolveSacrificeStock(selectedSacrifice, data, totals.items, Boolean(error || noInventory)) : null);
  const dayCount = (days) => `${count.format(days)} j après aujourd’hui`;
  function estimate(standing, remaining) {
    const range = estimateAdditionalDays(standing, remaining, data.cap);
    if (!range) return { text: 'Indisponible', detail: 'Estimation indisponible' };
    const [min, max] = range;
    if (max === 0) return { text: 'Aujourd’hui', detail: 'Aujourd’hui' };
    if (min === max) return { text: `≈ ${count.format(max)} j`, detail: dayCount(max) };
    return {
      text: `${count.format(min)} à ${count.format(max)} j`,
      detail: min === 0 ? `Aujourd’hui à ${dayCount(max)}` : `${count.format(min)} à ${dayCount(max)}`,
    };
  }
  function choose(tag, level) {
    if (targets[tag] === level) delete targets[tag];
    else targets[tag] = level;
    saveGoals();
  }
  function openSacrifice(event, item, tag, level) {
    sacrificeTrigger = event.currentTarget;
    selectedSacrifice = { item, tag, level };
    void refresh(true);
  }
  async function closeSacrifice() {
    const trigger = sacrificeTrigger;
    selectedSacrifice = null;
    sacrificeTrigger = null;
    await tick();
    if (trigger?.isConnected) trigger.focus({ preventScroll: true });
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
    const sacrificeId = selectedSacrifice?.item.id;
    try {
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
      if (selectedSacrifice && selectedSacrifice.item.id !== sacrificeId) void refresh(true);
    }
  }
  onMount(() => {
    try {
      const stored = JSON.parse(localStorage.getItem(goalKey) ?? '{}');
      if (stored && typeof stored === 'object' && !Array.isArray(stored)) {
        targets = Object.fromEntries(Object.entries(stored).flatMap(([tag, value]) => {
          const rank = toFiniteNumber(value);
          return Number.isSafeInteger(rank) && rank > 0 ? [[tag, rank]] : [];
        }));
      }
    } catch {}
    refresh();
    const timer = setInterval(() => {
      if (!document.hidden) refresh(true);
    }, 15000);
    return () => clearInterval(timer);
  });
</script>

{#snippet itemImage(item, size)}
  <span class="item-image" style:--image-size={size / 16 + 'rem'} aria-hidden="true">
    <RelicImage image={item.image} fallback={item.fallback_image} {size} />
    <svg class="item-placeholder" viewBox="0 0 24 24" fill="none" stroke="currentColor">
      <rect x="4" y="4" width="16" height="16" rx="3" stroke-dasharray="3 2.5" />
      <path d="M9.6 9.9a2.4 2.4 0 1 1 3.3 2.2c-.6.25-.9.6-.9 1.2v.45" />
      <circle cx="12" cy="16.4" r="0.4" fill="currentColor" />
    </svg>
  </span>
{/snippet}

<section class="syndicates-view" data-syndicates-view>
  <header class="syndicate-page-heading">
    <h1>Syndicats</h1>
    <p>Choisis un rang pour voir la réputation, les crédits et les objets nécessaires.</p>
    <button class="themed-button" type="button" disabled={!Object.keys(targets).length}
      onclick={() => { targets = {}; saveGoals(); }}>Effacer les objectifs</button>
  </header>

  {#if noInventory}
    <p class="syndicate-empty" role="status">Charge un inventaire depuis Réglages pour voir tes rangs de syndicat.</p>
  {:else if error}
    <p class="notice" role="status">{error}</p>
  {:else if !data && busy}
    <p class="syndicate-empty" role="status">Chargement des syndicats…</p>
  {/if}
  {#if wikiError}<p class="notice" role="alert">{wikiError}</p>{/if}

  {#if data}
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
      {@render goalsSummary()}

      <details class="daily-pools">
        <summary>Plafonds quotidiens · {data.cap == null ? 'plafond inconnu' : count.format(data.cap) + ' points par réserve'}</summary>
        <div class="daily-tools">
          {#if data.source}<p>Inventaire du {date.format(data.source * 1000)}</p>{/if}
          <button class="themed-button" type="button" onclick={() => refresh()} disabled={busy}>Actualiser</button>
        </div>
        <div class="daily-grid">
          {#each pools as pool (pool.id)}
            <section>
              <strong id={'pool-title-' + pool.id}>{pool.names.length > 1 ? 'Syndicats de faction' : pool.names[0]}</strong>
              {#if pool.remaining === null}
                <p>Solde quotidien inconnu</p>
              {:else}
                <p>{pool.remaining === 0 ? 'Aucun point disponible' : count.format(pool.remaining) + ' points disponibles'}</p>
                {#if data.cap != null}
                  <meter aria-labelledby={'pool-title-' + pool.id}
                    aria-valuetext={count.format(pool.remaining) + ' points disponibles sur ' + count.format(data.cap)}
                    min="0" max={data.cap} value={pool.remaining}></meter>
                {/if}
              {/if}
              {#if pool.names.length > 1}<p>{pool.names.join(', ')}</p>{/if}
            </section>
          {/each}
        </div>
      </details>
    </div>
  {:else if error || noInventory}
    <button class="themed-button" type="button" onclick={() => refresh()} disabled={busy}>Actualiser</button>
  {/if}
</section>

{#snippet syndicateCard(row)}
  {@const plan = plansByTag.get(row.tag)}
  {@const daily = poolsById.get(row.dailyBin)?.remaining}
  {@const standingKnown = row.standing != null}
  {@const availableSteps = row.steps.filter((step) => step.level > 0)}
  <article class="syndicate-card" data-syndicate-card={row.tag}>
    <header class="syndicate-heading">
      <h3>{row.name}</h3>
      <span class="syndicate-rank">
        {#if row.level == null}Rang inconnu
        {:else if row.title}Rang {row.level} · {row.title}
        {:else}Aucun rang
        {/if}
      </span>
      <div class="syndicate-links">
        {#if daily != null}
          <span data-syndicate-daily title={daily > 0 ? count.format(daily) + ' points disponibles aujourd’hui' : undefined}>
            {daily === 0 ? 'Plus de points aujourd’hui' : compact(daily) + ' pts restants du jour'}
          </span>
        {/if}
        {#if row.wikiPage}
          <button class="wiki-button" type="button" title="Ouvrir sur le Wiki" aria-label={'Wiki · ' + row.name}
            onclick={() => openWiki(row.wikiPage)}>
            <svg viewBox="0 0 16 16" width="14" height="14" fill="currentColor" aria-hidden="true">
              <path d="M9 2h5v5l-1.8-1.8L9 8.4 7.6 7l3.2-3.2L9 2zM4 4h3v1.5H4v7h7V9.5h1.5V13a.5.5 0 0 1-.5.5H3.5A.5.5 0 0 1 3 13V4.5A.5.5 0 0 1 3.5 4H4z" />
            </svg>
            <span>Wiki</span>
          </button>
        {/if}
      </div>
    </header>

    <div class="rank-progress">
      {#if standingKnown}
        <div class="standing-track" role="progressbar" aria-label={'Progression de ' + row.name}
          aria-valuenow={row.progress} aria-valuetext={count.format(row.standing) + ' points'}>
          <div class="standing-fill" style:width={row.progress + '%'}></div>
        </div>
        <span title={row.next == null ? undefined : count.format(row.remaining) + ' points jusqu’au rang ' + row.next}>
          {row.next == null ? 'Dernier palier' : compact(row.remaining) + ' pts jusqu’au rang ' + row.next}
        </span>
      {:else}
        <div class="standing-track standing-unknown" aria-hidden="true"></div>
        <span>Réputation inconnue</span>
      {/if}
    </div>

    {#if availableSteps.length}
      <div class="syndicate-targets" role="group" aria-label="Rang visé">
        <span aria-hidden="true">Rang visé</span>
        {#each availableSteps as step (step.level)}
          <button class="themed-button rank-button" type="button" aria-label={'Rang ' + step.level}
            aria-pressed={plan?.target === step.level} data-syndicate-goal={step.level}
            onclick={() => choose(row.tag, step.level)}>{step.level}</button>
        {/each}
      </div>
    {/if}

    {#each plan?.steps ?? [] as step (step.level)}
      <div class="syndicate-step" data-syndicate-step={step.level}>
        <div class="step-heading">
          <strong>Rang {step.level}{step.title ? ' · ' + step.title : step.level === 0 ? ' · Neutre' : ''}</strong>
          {#if step.standing == null}<span>Réputation inconnue</span>
          {:else}<span title={count.format(step.standing) + ' points'}>{compact(step.standing)} points</span>{/if}
          {#if step.initiation}<span class="warning">Adhésion comprise</span>{/if}
        </div>
        {#if step.credits || step.items.length}
          <div class="sacrifice-tiles">
            {#if step.credits}
              <div class="sacrifice-tile" data-item-tile="credits">
                <img class="credit-image" src={creditsIcon} width="56" height="56" alt="">
                <span class="tile-label">Crédits</span>
                <span class:shortage={data.credits != null && step.credits > data.credits}
                  title={count.format(step.credits) + ' crédits' + (data.credits == null ? ' · Solde inconnu' : '')}>{compact(step.credits)}</span>
              </div>
            {/if}
            {#each step.items as item (item.id)}
              <button class="sacrifice-tile" type="button" aria-label={item.name + ' · fiche de sacrifice'}
                title={item.name + ' · ' + stockLabel(item)} data-item-tile={item.id}
                onclick={(event) => openSacrifice(event, item, row.tag, step.level)}>
                {@render itemImage(item, 56)}
                <span class="tile-label">{item.name}</span>
                <span class:shortage={missing(item) > 0}
                  data-item-tile-missing={missing(item) > 0 ? item.id : undefined}>{stockCount(item)}</span>
              </button>
            {/each}
          </div>
        {/if}
      </div>
    {/each}
  </article>
{/snippet}

{#snippet goalsSummary()}
  <aside class="syndicate-plan" aria-labelledby="syndicate-plan-title" data-syndicates-totals>
    <h2 id="syndicate-plan-title">Coûts des rangs visés</h2>
    {#if unresolvedTargets.length}
      <p class="warning" role="status">Total incomplet · Rang non confirmé pour {unresolvedTargets.map(tag => data.rows.find(row => row.tag === tag)?.name ?? tag).join(', ')}.</p>
    {/if}
    {#if plans.length}
      {#each totals.conflicts as [first, second] (first + second)}
        <p class="warning" data-syndicate-conflict>{first} et {second} se font mutuellement perdre des points de réputation.</p>
      {/each}
      {@const creditShortfall = data.credits == null ? null : Math.max(0, totals.credits - data.credits)}
      <div class="plan-row plan-credits" role="group"
        aria-label={count.format(totals.credits) + ' crédits' + (creditShortfall == null ? ' · Solde inconnu' : creditShortfall > 0 ? ' · ' + count.format(creditShortfall) + ' manquant(s)' : '')}>
        <img src={creditsIcon} width="16" height="16" alt="">
        <span>{compact(totals.credits)}</span>
        {#if creditShortfall == null}
          <span class="plan-muted">Solde inconnu</span>
        {:else if creditShortfall > 0}
          <span class="shortage">{compact(creditShortfall)} manquant(s)</span>
        {/if}
      </div>
      {#if totals.items.length}
        <ul class="syndicate-items">
          {#each totals.items as item (item.id)}
            <li class="plan-row" data-syndicate-total-item={item.id} aria-label={item.name + ' · ' + stockLabel(item)}>
              <button type="button" class="plan-item" aria-label={item.name + ' · fiche de sacrifice'}
                title={item.name} onclick={(event) => openSacrifice(event, item, null, null)}>
                {@render itemImage(item, 16)}
                <span class="plan-label">{item.name}</span>
              </button>
              <span class={missing(item) > 0 ? 'shortage' : unresolvedTargets.length ? 'plan-muted' : 'available'} title={stockLabel(item)}>{stockCount(item)}</span>
            </li>
          {/each}
        </ul>
      {/if}
      <div class="plan-pools">
        {#each totals.pools as pool (pool.id)}
          {@const remaining = poolsById.get(pool.id)?.remaining ?? null}
          {@const name = pool.names.join(', ')}
          {#if pool.partial}
            <div class="plan-row plan-pool" data-syndicate-pool={pool.id}>
              <span class="plan-label" title={name}>{name}</span>
              <span class="plan-muted">{pool.standing ? 'Au moins ' + count.format(pool.standing) + ' points' : 'Réputation inconnue'}</span>
            </div>
          {:else}
          {@const days = estimate(pool.standing, remaining)}
          <div class="plan-row plan-pool" role="group" data-syndicate-pool={pool.id}
            aria-label={count.format(pool.standing) + ' points · ' + name + ' · ' + days.detail + (remaining === null ? ' · Solde quotidien inconnu' : '')}>
            <span class="plan-label" title={name}>{name}</span>
            <span class="plan-muted" title={count.format(pool.standing) + ' points'}>{compact(pool.standing)}</span>
            <span class="plan-muted" title={days.detail + (remaining === null ? ' · Solde quotidien inconnu' : '')}>{days.text}</span>
          </div>
          {/if}
        {/each}
      </div>
    {:else if !unresolvedTargets.length}
      <p class="plan-muted">Aucun objectif de rang sélectionné.</p>
    {/if}
  </aside>
{/snippet}

{#if sacrifice}
  <SyndicateSacrificeDetail item={sacrifice.item} stockFresh={sacrifice.fresh} relicStock={data?.relicStock}
    inventoryRevision={data?.revision}
    recipeProtection={protectedItemId === sacrifice.item.id ? data?.sacrificeProtection : null}
    {onSources} {onMarket} {lookupLoadedRelic} {quoteFor} {quoteBusy} {quoteIssue} {onLoadRelicQuotes} {loadBaroHistory}
    onClose={closeSacrifice} />
{/if}

<style>
  .syndicates-view {
    --syndicate-muted: var(--text-muted, light-dark(var(--muted), #8d9ab3));
    --syndicate-secondary: var(--text-secondary, var(--muted));
    --syndicate-danger: var(--electron-danger, var(--warning));
    --syndicate-border: var(--ui-panel-border, light-dark(var(--border), rgb(212 168 67 / .1)));
    --syndicate-control-border: var(--ui-control-border, var(--syndicate-border));
    --syndicate-hover: var(--surface-hover, light-dark(var(--control), rgb(255 255 255 / .05)));
    color: var(--text-primary, inherit);
    font-family: var(--font-body, inherit);
    line-height: 1.5;
  }
  .syndicate-page-heading { margin-block-end: 1rem; flex-wrap: wrap; align-items: center; gap: .75rem; }
  .syndicate-page-heading h1 {
    margin: 0;
    font-family: var(--electron-display, inherit);
    font-size: 1.875rem;
    font-weight: 600;
    letter-spacing: .03em;
  }
  .syndicate-page-heading p { margin: 0; color: var(--syndicate-muted); font-size: var(--type-small); line-height: 1rem; }
  .syndicate-page-heading button { margin-inline-start: auto; }
  .syndicate-empty {
    min-block-size: min(15rem, 40vh);
    display: grid;
    place-items: center;
    margin: 0;
    padding: 2rem;
    color: var(--syndicate-muted);
    text-align: center;
  }
  .themed-button {
    padding: .25rem .625rem;
    border: 1px solid var(--syndicate-control-border);
    border-radius: var(--radius-md, .42rem);
    background: var(--bg-surface, var(--panel));
    color: var(--syndicate-secondary);
    font-size: var(--type-small);
    line-height: 1rem;
    transition: color .15s, border-color .15s, background-color .15s;
    white-space: nowrap;
  }
  .themed-button:hover:not(:disabled) { border-color: var(--accent); color: var(--accent); }
  .themed-button:disabled { opacity: .5; cursor: not-allowed; }
  .syndicate-layout {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: .75rem;
    padding: .25rem;
  }
  .syndicate-cards, .syndicate-group { display: flex; flex-direction: column; min-inline-size: 0; }
  .syndicate-cards { gap: 1rem; }
  .syndicate-group { gap: .5rem; }
  .syndicate-group h2 {
    margin: 0;
    font-size: var(--type-small);
    line-height: 1rem;
    font-weight: 600;
    letter-spacing: .025em;
    text-transform: uppercase;
    color: var(--syndicate-muted);
  }
  .syndicate-card, .syndicate-plan, .daily-pools {
    min-inline-size: 0;
    padding: .75rem;
    border: 1px solid var(--syndicate-border);
    border-radius: var(--radius-lg, .62rem);
    background: var(--ui-panel-bg, var(--panel));
  }
  .syndicate-card, .syndicate-step, .syndicate-plan { display: flex; flex-direction: column; }
  .syndicate-card { gap: .5rem; }
  .syndicate-heading { flex-wrap: wrap; justify-content: flex-start; align-items: baseline; gap: .25rem .5rem; }
  .syndicate-heading h3, .syndicate-plan h2 { margin: 0; font-size: max(12px, .875rem); font-weight: 600; line-height: 1.25rem; }
  .syndicate-links, .wiki-button, .rank-progress, .syndicate-targets, .daily-tools {
    display: flex;
    align-items: center;
    gap: .5rem;
  }
  .syndicate-links, .daily-tools { flex-wrap: wrap; }
  .rank-progress > span { white-space: nowrap; }
  .syndicate-links { margin-inline-start: auto; justify-content: flex-end; }
  .syndicate-rank, .syndicate-links, .rank-progress, .syndicate-targets, .step-heading {
    color: var(--syndicate-muted);
    font-size: var(--type-small);
    line-height: 1rem;
  }
  .wiki-button {
    block-size: 2rem;
    gap: .3rem;
    padding: 0 .5rem;
    border: 0;
    border-radius: var(--radius-md, .42rem);
    background: transparent;
    font-family: var(--electron-display, inherit);
    font-size: var(--type-small);
    line-height: 1.5;
    white-space: nowrap;
  }
  .wiki-button:hover { background: var(--bg-hover, light-dark(var(--control), #1f2b3f)); color: var(--text-primary, inherit); }
  .standing-track, .standing-fill { block-size: .375rem; border-radius: 999px; }
  .standing-track {
    flex: 1;
    background: color-mix(in srgb, var(--syndicate-muted) 25%, transparent);
  }
  .standing-fill { background: var(--accent); }
  .standing-unknown {
    border: 1px dashed var(--syndicate-muted);
    background: transparent;
  }
  .syndicate-targets { flex-wrap: wrap; gap: .375rem; }
  .rank-button { block-size: 1.5rem; padding: 0 .5rem; }
  .rank-button[aria-pressed=true] {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 18%, transparent);
    color: var(--accent);
    font-weight: 600;
  }
  .syndicate-step {
    gap: .25rem;
    padding-block-start: .5rem;
    border-block-start: 1px solid var(--syndicate-border);
  }
  .step-heading { display: flex; flex-wrap: wrap; align-items: baseline; column-gap: .5rem; }
  .step-heading strong { color: var(--syndicate-secondary); font-weight: 600; }
  .sacrifice-tiles { display: flex; flex-wrap: wrap; align-items: flex-start; gap: .5rem; }
  .sacrifice-tile {
    display: flex;
    flex-direction: column;
    align-items: center;
    inline-size: 6rem;
    max-inline-size: 100%;
    gap: .25rem;
    padding: .25rem;
    border: 1px solid transparent;
    border-radius: .5rem;
    background: transparent;
    color: var(--syndicate-secondary);
    text-align: center;
    font-size: var(--type-small);
    line-height: 1.25;
    transition: background-color .15s, border-color .15s;
  }
  button.sacrifice-tile:hover {
    border-color: var(--accent-dim, var(--accent));
    background: var(--syndicate-hover);
  }
  .tile-label {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    overflow: hidden;
    overflow-wrap: anywhere;
  }
  .item-image { display: grid; place-items: center; inline-size: var(--image-size); block-size: var(--image-size); flex: none; }
  .item-image :global(img) { max-inline-size: 100%; max-block-size: 100%; }
  .item-placeholder {
    inline-size: min(100%, 3rem);
    block-size: min(100%, 3rem);
    color: var(--syndicate-muted);
    opacity: .3;
  }
  .item-image:has(:global(img)) .item-placeholder { display: none; }
  .credit-image { inline-size: 3.5rem; block-size: 3.5rem; object-fit: contain; }
  .syndicate-plan {
    align-self: start;
    gap: .75rem;
    border-inline-end: 1px solid var(--syndicate-border);
    font-size: var(--type-small);
    line-height: 1rem;
  }
  .syndicate-plan h2 { color: var(--text-primary, inherit); }
  .syndicate-plan p { margin: 0; }
  .plan-muted { color: var(--syndicate-muted); }
  .warning { color: var(--warning); }
  .shortage { color: var(--syndicate-danger); }
  .available { color: var(--success); }
  .plan-row, .plan-item { display: flex; align-items: center; gap: .5rem; min-inline-size: 0; color: var(--syndicate-secondary); }
  .plan-credits img { inline-size: 1rem; block-size: 1rem; object-fit: contain; }
  .plan-item {
    flex: 1;
    border: 0;
    border-radius: var(--radius-md, .42rem);
    padding: 0;
    background: transparent;
    text-align: start;
  }
  .plan-item:hover { background: var(--syndicate-hover); }
  .plan-label { flex: 1; min-inline-size: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .plan-row > span:not(.plan-label) { white-space: nowrap; }
  .plan-pool { align-items: baseline; }
  .syndicate-items, .plan-pools { display: flex; flex-direction: column; gap: .25rem; }
  .syndicate-items { margin: 0; padding: 0; list-style: none; }
  .daily-pools { grid-column: 1 / -1; color: var(--syndicate-secondary); font-size: var(--type-small); }
  .daily-pools summary { cursor: pointer; }
  .daily-tools { justify-content: space-between; margin-block: .5rem; }
  .daily-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 11rem), 1fr)); gap: .65rem; }
  .daily-grid section { border-inline-start: 2px solid var(--syndicate-border); padding-inline: .65rem; }
  .daily-grid meter { inline-size: 100%; }
  .daily-grid meter::-webkit-meter-bar { background: var(--syndicate-border); border: 0; }
  .daily-grid meter::-webkit-meter-optimum-value { background: var(--accent); }
  .daily-grid meter::-moz-meter-bar { background: var(--accent); }
  @media (max-width: 800px) {
    .syndicate-page-heading h1 { font-size: 1.5rem; }
  }
  @media (min-width: 80rem) {
    .syndicate-layout { grid-template-columns: minmax(0, 1fr) 22rem; }
    .syndicate-plan {
      position: sticky;
      inset-block-start: .25rem;
      max-block-size: calc(100vh - var(--titlebar-height, 0px) - var(--statusbar-height, 0px) - .5rem);
      overflow-y: auto;
    }
  }
</style>
