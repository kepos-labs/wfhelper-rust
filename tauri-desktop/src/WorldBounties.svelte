<script>
  import { secondsRemaining } from './worldDisplay.js';

  let { bounties, now, onSources, onItem, compact = false } = $props();
  const collapsedKey = 'wfhelper-rust:world-bounty-collapsed';
  let collapsed = $state.raw(readCollapsed());
  let faction = $state('');
  let query = $state('');
  const percent = new Intl.NumberFormat('fr-FR', { maximumFractionDigits: 2 });
  const normalize = value => value.normalize('NFD').replace(/\p{Diacritic}/gu, '').toLowerCase();
  const shown = $derived((bounties ?? []).filter(group => (!faction || group.name === faction)
    && (group.end == null || group.end > now))
    .map(group => ({ ...group, jobs: group.jobs.filter(job => (job.end == null || job.end > now)
      && normalize([job.name, job.detail, ...job.rewards].join(' ')).includes(normalize(query.trim()))) }))
    .filter(group => group.jobs.length));
  const columns = $derived(compact ? [
    shown.filter((_, index) => index % 2 === 0),
    shown.filter((_, index) => index % 2 === 1),
  ] : [shown]);

  function readCollapsed() {
    try {
      const entries = JSON.parse(localStorage.getItem(collapsedKey) ?? '[]');
      return Array.isArray(entries) ? entries.filter(entry => typeof entry === 'string').slice(0, 100) : [];
    } catch { return []; }
  }

  function toggleGroup(id, open) {
    const closed = collapsed.includes(id);
    if (open !== closed) return;
    collapsed = open ? collapsed.filter(entry => entry !== id) : [...collapsed, id];
    try { localStorage.setItem(collapsedKey, JSON.stringify(collapsed)); } catch {}
  }

  function rewardDetails(job, reward) {
    return job.rewardCatalogue?.[reward.trim().toLowerCase().replace(/\s+/gu, ' ')];
  }

  function recoverImage(event, item) {
    const image = event.currentTarget;
    if (item.fallbackImage && image.getAttribute('src') !== item.fallbackImage) image.src = item.fallbackImage;
    else image.hidden = true;
  }
</script>

{#snippet rewardName(syndicate, job, reward, source)}
  {@const item = rewardDetails(job, reward)}
  {@const entry = { ...item, name: reward, bounty: { syndicate, job: job.name, levels: job.levels, ...source } }}
  {#if item?.id && (onItem || onSources)}
    <button class="bounty-reward" type="button" aria-label={(onItem ? 'Voir la fiche de ' : 'Voir les sources de ') + reward}
      onclick={() => (onItem ?? onSources)(entry)}>
      {@render rewardImage(item)}
      {reward}
    </button>
  {:else}
  <span class="bounty-reward">
    {@render rewardImage(item)}
    {reward}
  </span>
  {/if}
{/snippet}

{#snippet rewardImage(item)}
  {#if item?.image || item?.fallbackImage}
    <img src={item.image ?? item.fallbackImage} width="22" height="22" alt="" loading="lazy"
      onerror={(event) => recoverImage(event, item)}>
  {/if}
{/snippet}

{#if !compact}
<search class="filters" aria-label="Filtrer les mises à prix">
  <label>Syndicat<select bind:value={faction}>
    <option value="">Tous</option>
    {#each bounties ?? [] as group}<option value={group.name}>{group.name}</option>{/each}
  </select></label>
  <label>Rechercher une prime ou une récompense<input bind:value={query} type="search"></label>
</search>
{/if}
{#if shown.length}
<div class="bounty-columns" class:compact>
  {#each columns as column, index (index)}
  <div>
  {#each column as group (group.id ?? group.name)}
  {@const groupId = group.id ?? group.name}
  <details class="bounty-group" open={!collapsed.includes(groupId)}
    ontoggle={(event) => toggleGroup(groupId, event.currentTarget.open)}>
    <summary>
      <strong>{group.name}</strong>
      {#if group.end != null}<span class="bounty-timer">{secondsRemaining(group.end, now)}</span>{/if}
      <span class="bounty-count">{group.jobs.length} {group.jobs.length > 1 ? 'mises à prix' : 'mise à prix'}</span>
    </summary>
    <div class={compact ? 'bounty-jobs' : 'cards'}>
      {#each group.jobs as job}
        {#if compact}
          <details class="bounty-job">
            <summary><span>{job.name}{#if job.detail} · <small>{job.detail}</small>{/if}</span>
              {#if job.levels?.length}<span class="job-levels">{job.levels.join('–')}</span>{/if}</summary>
            <div class="job-rewards">{@render rewardEntries(group, job)}</div>
          </details>
        {:else}
        <article>
          <h3>{job.name}</h3>
          {#if job.detail}<p>{job.detail}</p>{/if}
          {#if job.levels?.length}<p>Niveaux {job.levels.join('–')}</p>{/if}
          {#if job.end != null && job.end !== group.end}<p>Fin dans {secondsRemaining(job.end, now)}</p>{/if}
          {#if job.stages || job.rewards.length}
            <details>
              <summary>{job.stages ? 'Récompenses par étape' : 'Récompenses possibles'}
                {#if job.stages?.rotation} · Rotation {job.stages.rotation}{/if}</summary>
              {@render rewardEntries(group, job)}
            </details>
          {/if}
        </article>
        {/if}
      {/each}
    </div>
  </details>
  {/each}
  </div>
  {/each}
</div>
{:else}
  <p role="status">Aucune mise à prix active pour ces filtres dans le relevé.</p>
{/if}

{#snippet rewardEntries(group, job)}
  {#if job.stages}
    {#each job.stages.groups as stageGroup}
      {@const stage = stageGroup.stage === 'Final Stage' ? 'Étape finale' : stageGroup.stage}
      <table class="bounty-stage">
        <caption>{stage}</caption>
        <thead><tr><th scope="col">Récompense</th><th scope="col">Chance</th></tr></thead>
        <tbody>{#each stageGroup.rows as reward}
          <tr><th scope="row">{@render rewardName(group.name, job, reward.item, {
            stage, rotation: job.stages.rotation, chance: reward.chance, rarity: reward.rarity,
          })}</th><td>{reward.chance == null ? 'Inconnue' : percent.format(reward.chance) + ' %'}</td></tr>
        {/each}</tbody>
      </table>
    {/each}
    <p><a href="https://www.warframe.com/droptables" target="_blank" rel="noreferrer">Tables officielles PC</a></p>
  {:else}
    <p>Détail par étape indisponible pour ce relevé.</p>
    {#if job.rewards.length}
      <ul>{#each job.rewards as reward}<li>{@render rewardName(group.name, job, reward)}</li>{/each}</ul>
    {/if}
  {/if}
{/snippet}

<style>
  .bounty-columns.compact { display: grid; grid-template-columns: minmax(0, 1fr); gap: 0 1.25rem; }
  @media (width >= 1024px) {
    .bounty-columns.compact { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  }
  .bounty-columns > div { min-inline-size: 0; }
  .bounty-group { margin-block: 1.5rem; }
  .compact .bounty-group { margin: 0; padding-block: .35rem; border-block-end: 1px solid var(--border); }
  .bounty-group h3 { margin: 0; font-size: 1.08rem; }
  .bounty-group > summary { margin-block-end: .55rem; }
  .bounty-group > summary strong { margin-inline-end: .35rem; }
  .bounty-timer { font-variant-numeric: tabular-nums; white-space: nowrap; }
  .bounty-count { float: inline-end; color: var(--muted); font-size: var(--type-small); }
  .bounty-jobs { margin-inline-start: .9rem; }
  .bounty-job { margin-block: 0; padding-block: .28rem; font-size: max(12px, .875rem); }
  .bounty-job summary:hover { background: var(--control); }
  .bounty-job small { color: var(--muted); }
  .job-rewards { margin: .25rem 0 0 .45rem; padding-inline-start: .8rem; border-inline-start: 2px solid var(--accent); }
  .job-levels { float: inline-end; margin-inline-start: .5rem; color: var(--accent); }
  details { margin-block-start: .45rem; }
  summary { cursor: pointer; }
  .bounty-stage { inline-size: 100%; margin-block: .7rem; }
  .bounty-stage caption { text-align: start; font-weight: 600; }
  .bounty-stage tbody th { font-weight: normal; }
  .bounty-stage td { white-space: nowrap; }
  .bounty-reward { display: inline-flex; gap: .35rem; align-items: center; }
  button.bounty-reward { padding: .18rem .3rem; text-align: start; color: var(--accent); background: transparent; border: 0; }
  .bounty-reward img { object-fit: contain; }
</style>
