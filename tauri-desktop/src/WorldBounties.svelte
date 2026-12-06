<script>
  import { secondsRemaining } from './worldDisplay.js';

  let { bounties, now, onSources } = $props();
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
  <span class="bounty-reward">
    {#if item?.image || item?.fallbackImage}
      <img src={item.image ?? item.fallbackImage} width="22" height="22" alt="" loading="lazy"
        onerror={(event) => recoverImage(event, item)}>
    {/if}
    {#if item?.id && onSources}
      <button type="button" aria-label={'Voir les sources de ' + reward}
        onclick={() => onSources({
          id: item.id, name: reward, bounty: { syndicate, job: job.name, levels: job.levels, ...source },
        })}>{reward}</button>
    {:else}
      {reward}
    {/if}
  </span>
{/snippet}

<search class="filters" aria-label="Filtrer les mises à prix">
  <label>Syndicat<select bind:value={faction}>
    <option value="">Tous</option>
    {#each bounties ?? [] as group}<option value={group.name}>{group.name}</option>{/each}
  </select></label>
  <label>Rechercher une prime ou une récompense<input bind:value={query} type="search"></label>
</search>
{#each shown as group (group.id ?? group.name)}
  {@const groupId = group.id ?? group.name}
  <details class="bounty-group" open={!collapsed.includes(groupId)}
    ontoggle={(event) => toggleGroup(groupId, event.currentTarget.open)}>
    <summary>
      <strong>{group.name}</strong> · {group.jobs.length} {group.jobs.length > 1 ? 'mises à prix' : 'mise à prix'}
      {#if group.end != null} · Renouvellement dans {secondsRemaining(group.end, now)}{/if}
    </summary>
    <div class="cards">
      {#each group.jobs as job}
        <article>
          <h3>{job.name}</h3>
          {#if job.detail}<p>{job.detail}</p>{/if}
          {#if job.levels?.length}<p>Niveaux {job.levels.join('–')}</p>{/if}
          {#if job.end != null && job.end !== group.end}<p>Fin dans {secondsRemaining(job.end, now)}</p>{/if}
          {#if job.stages}
            <details>
              <summary>Récompenses par étape{#if job.stages.rotation} · Rotation {job.stages.rotation}{/if}</summary>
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
            </details>
          {:else if job.rewards.length}
            <details>
              <summary>Récompenses possibles</summary>
              <p>Détail par étape indisponible pour ce relevé.</p>
              <ul>{#each job.rewards as reward}<li>{@render rewardName(group.name, job, reward)}</li>{/each}</ul>
            </details>
          {/if}
        </article>
      {/each}
    </div>
  </details>
{:else}
  <p role="status">Aucune mise à prix active pour ces filtres dans le relevé.</p>
{/each}

<style>
  .bounty-group { margin-block: 1.5rem; }
  .bounty-group h3 { margin: 0; font-size: 1.08rem; }
  .bounty-group > summary { margin-block-end: .55rem; }
  details { margin-block-start: .45rem; }
  summary { cursor: pointer; }
  .bounty-stage { inline-size: 100%; margin-block: .7rem; }
  .bounty-stage caption { text-align: start; font-weight: 600; }
  .bounty-stage tbody th { font-weight: normal; }
  .bounty-stage td { white-space: nowrap; }
  .bounty-reward { display: inline-flex; gap: .35rem; align-items: center; }
  .bounty-reward img { object-fit: contain; }
</style>
