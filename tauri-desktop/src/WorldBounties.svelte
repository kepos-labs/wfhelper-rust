<script>
  import { remaining } from './worldDisplay.js';

  let { bounties, now } = $props();
  let faction = $state('');
  let query = $state('');
  const percent = new Intl.NumberFormat('fr-FR', { maximumFractionDigits: 2 });
  const normalize = value => value.normalize('NFD').replace(/\p{Diacritic}/gu, '').toLowerCase();
  const shown = $derived((bounties ?? []).filter(group => !faction || group.name === faction)
    .map(group => ({ ...group, jobs: group.jobs.filter(job => (job.end == null || job.end > now)
      && normalize([job.name, ...job.rewards].join(' ')).includes(normalize(query.trim()))) }))
    .filter(group => group.jobs.length));
</script>

<search class="filters" aria-label="Filtrer les mises à prix">
  <label>Syndicat<select bind:value={faction}>
    <option value="">Tous</option>
    {#each bounties ?? [] as group}<option value={group.name}>{group.name}</option>{/each}
  </select></label>
  <label>Rechercher une prime ou une récompense<input bind:value={query} type="search"></label>
</search>
{#each shown as group}
  <section class="bounty-group" aria-label={group.name}>
    <h2>{group.name}</h2>
    <div class="cards">
      {#each group.jobs as job}
        <article>
          <h3>{job.name}</h3>
          {#if job.levels?.length}<p>Niveaux {job.levels.join('–')}</p>{/if}
          {#if job.end != null}<p>{remaining(job.end, now)}</p>{/if}
          {#if job.stages}
            <details>
              <summary>Récompenses par étape · Rotation {job.stages.rotation}</summary>
              {#each job.stages.groups as group}
                <table class="bounty-stage">
                  <caption>{group.stage === 'Final Stage' ? 'Étape finale' : group.stage}</caption>
                  <thead><tr><th scope="col">Récompense</th><th scope="col">Chance</th></tr></thead>
                  <tbody>{#each group.rows as reward}
                    <tr><th scope="row">{reward.item}</th><td>{reward.chance == null ? 'Inconnue' : percent.format(reward.chance) + ' %'}</td></tr>
                  {/each}</tbody>
                </table>
              {/each}
              <p><a href="https://www.warframe.com/droptables" target="_blank" rel="noreferrer">Tables officielles PC</a></p>
            </details>
          {:else if job.rewards.length}
            <details>
              <summary>Récompenses possibles</summary>
              <p>Détail par étape indisponible pour ce relevé.</p>
              <ul>{#each job.rewards as reward}<li>{reward}</li>{/each}</ul>
            </details>
          {/if}
        </article>
      {/each}
    </div>
  </section>
{:else}
  <p role="status">Aucune mise à prix active pour ces filtres dans le relevé.</p>
{/each}

<style>
  .bounty-group { margin-block: 1.5rem; }
  .bounty-group h3 { margin: 0; font-size: 1.08rem; }
  details { margin-block-start: .45rem; }
  summary { cursor: pointer; }
  .bounty-stage { inline-size: 100%; margin-block: .7rem; }
  .bounty-stage caption { text-align: start; font-weight: 600; }
  .bounty-stage tbody th { font-weight: normal; }
  .bounty-stage td { white-space: nowrap; }
</style>