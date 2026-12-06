<script>
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import RelicImage from './RelicImage.svelte';
  import { dailyPools, estimateAdditionalDays } from './syndicatePools.js';

  let { onSources } = $props();

  const count = new Intl.NumberFormat('fr-FR');
  const date = new Intl.DateTimeFormat('fr-FR', { dateStyle: 'short', timeStyle: 'medium' });
  const categories = ['Tous', 'Syndicats', 'Mondes ouverts', 'Autres'];
  let data = $state.raw(null);
  let busy = $state(false);
  let error = $state('');
  let category = $state(categories[0]);
  let query = $state('');
  const goalKey = 'wfhelper-rust:syndicate-goals';
  let targets = $state({});
  const rows = $derived((data?.rows ?? []).filter((row) =>
    (category === 'Tous' || row.kind === category) && row.name.toLowerCase().includes(query.trim().toLowerCase())));
  const pools = $derived(data ? dailyPools(data.rows, data.cap) : []);
  const poolsById = $derived(new Map(pools.map((pool) => [pool.id, pool])));
  const plans = $derived((data?.rows ?? []).flatMap((row) => {
    const target = targets[row.tag];
    if (target == null || !row.steps.some((step) => step.level === target)) return [];
    return [{ row, target, steps: row.steps.filter((step) => step.level <= target) }];
  }));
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
  function choose(tag, value) {
    if (value === '') delete targets[tag];
    else targets[tag] = Number(value);
    saveGoals();
  }
  function saveGoals() {
    try { localStorage.setItem(goalKey, JSON.stringify(targets)); } catch {}
  }
  async function refresh() {
    if (busy) return;
    busy = true;
    try {
      data = await invoke('syndicate_snapshot');
      error = data.warning ?? '';
    } catch (problem) { error = String(problem); }
    finally { busy = false; }
  }
  onMount(() => {
    try {
      const stored = JSON.parse(localStorage.getItem(goalKey) ?? '{}');
      if (stored && typeof stored === 'object' && !Array.isArray(stored)) targets = stored;
    } catch {}
    refresh();
  });
</script>

{#snippet sacrificeItem(item)}
  <li>
    <button class="sacrifice-source" type="button" aria-label={item.name + ' · sources d’acquisition'}
      onclick={() => onSources({ id: item.id, name: item.name })}>
      <RelicImage image={item.image} fallback={item.fallback_image} size={24} />
      {item.name}
    </button>
    <span>{count.format(item.owned)} / {count.format(item.count)} en stock{#if missing(item)} · {count.format(missing(item))} manquant(s){/if}</span>
  </li>
{/snippet}

<header>
  <div><h1>Syndicats</h1><p>{data?.source ? date.format(data.source * 1000) : 'Inventaire indisponible'}</p></div>
  <button onclick={refresh} disabled={busy}>Actualiser</button>
</header>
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
{/if}
<div class="eras" aria-label="Catégories de syndicat">
  {#each categories as label}
    <button aria-pressed={category === label} onclick={() => { category = label; }}>{label}</button>
  {/each}
</div>
<div class="filters"><label class="search">Recherche<input type="search" bind:value={query}></label></div>
{#if error}<p class="notice" role="status">{error}</p>{/if}
{#if data && !rows.length}<p>Aucun syndicat pour ces filtres.</p>{/if}
<div class="cards">
  {#each rows as row (row.tag)}
    <article>
      <h2>{row.name}</h2>
      {#if row.standing == null}
        <p>Rang et réputation inconnus</p>
      {:else}
        <p>{row.title ?? 'Rang ' + row.level} · {count.format(row.standing)} points</p>
      {/if}
      {#if row.standing != null && row.next != null}
        <progress aria-label={'Progression de ' + row.name} max="100" value={row.progress}></progress>
        <p>{count.format(row.remaining)} points jusqu’au rang {row.next}</p>
      {:else if row.standing != null}<p>Dernier palier</p>{/if}
      {#if row.steps.length}
        <label class="syndicate-target" for={'syndicate-target-' + row.tag}>Rang visé</label>
        <select id={'syndicate-target-' + row.tag} name={'target-' + row.tag} value={targets[row.tag] ?? ''}
          onchange={(event) => choose(row.tag, event.currentTarget.value)}>
          <option value="">Aucun objectif</option>
          {#each row.steps as step (step.level)}
            <option value={step.level}>Rang {step.level}{step.title ? ' · ' + step.title : ''}</option>
          {/each}
        </select>
      {/if}
    </article>
  {/each}
</div>
{#if plans.length}
  <section class="syndicate-plan" aria-labelledby="syndicate-plan-title">
    <header>
      <div><h2 id="syndicate-plan-title">Coûts des rangs visés</h2><p>{count.format(totals.credits)} crédits
        {#if data.credits != null} · {count.format(Math.max(0, totals.credits - data.credits))} manquant(s){/if}</p></div>
      <button onclick={() => { targets = {}; saveGoals(); }}>Effacer les objectifs</button>
    </header>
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
    {#each plans as plan (plan.row.tag)}
      <details>
        <summary>{plan.row.name} · Rang {plan.target}</summary>
        <ol>
          {#each plan.steps as step (step.level)}
            <li>Rang {step.level}{step.title ? ' · ' + step.title : ''} · {count.format(step.standing)} points
              {#if step.credits} · {count.format(step.credits)} crédits{/if}
              {#if step.initiation} · Adhésion comprise{/if}
              {#if step.items.length}
                <ul class="syndicate-items">
                  {#each step.items as item (item.id)}
                    {@render sacrificeItem(item)}
                  {/each}
                </ul>
              {/if}
            </li>
          {/each}
        </ol>
      </details>
    {/each}
  </section>
{/if}

<style>
  .syndicate-target { display: block; margin-block: .7rem .25rem; color: var(--muted); }
  .daily-pools { margin-block: 1rem; padding: .85rem; background: var(--panel); border: 1px solid var(--border); border-radius: .6rem; }
  .daily-pools summary { cursor: pointer; }
  .daily-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 12rem), 1fr)); gap: .75rem; margin-block-start: .8rem; }
  .daily-grid section { border-inline-start: 2px solid var(--border); padding-inline: .65rem; }
  .daily-grid progress { accent-color: var(--accent); inline-size: 100%; }
  article select { max-inline-size: 100%; }
  .syndicate-plan { margin-block: 1.4rem; border: 1px solid var(--border); border-radius: .6rem; padding: 1rem; background: var(--panel); }
  .syndicate-plan details { margin-block: .45rem; }
  .syndicate-plan summary { cursor: pointer; }
  .syndicate-items { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 14rem), 1fr)); gap: .3rem .6rem; list-style: none; padding: 0; }
  .syndicate-items li { display: flex; flex-wrap: wrap; gap: .25rem .4rem; align-items: center; }
  .sacrifice-source { display: inline-flex; gap: .4rem; align-items: center; min-block-size: 24px; min-inline-size: 24px; text-align: start; }
  .syndicate-items :global(img) { flex-shrink: 0; }
</style>
