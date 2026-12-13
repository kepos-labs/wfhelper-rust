<script>
  import { periodEnd } from './worldTracker.js';
  import { remaining } from './worldDisplay.js';

  import RelicImage from './RelicImage.svelte';

  let { calendar, source, now, onEquipment, onSources, onItem, compact = false } = $props();
  const valid = $derived(Number.isFinite(source) && source <= now
    && periodEnd('weekly', source) === periodEnd('weekly', now));
  const modes = [
    { id: 'normal', label: 'Normal', detail: 'Choisis une Warframe pour le parcours de récompenses.' },
    { id: 'steel', label: 'Route de l’Acier', detail: 'Le premier choix Incarnon se débloque au palier 5, le second au palier 10.' },
  ];
</script>

{#if valid}
  {#if !compact}<p>Réinitialisation hebdomadaire dans {remaining(periodEnd('weekly', now), now)}.</p>{/if}
{:else}
  <p>Relevé de la semaine indisponible. Actualise Monde pour vérifier les choix du Circuit.</p>
{/if}
{#each modes as mode (mode.id)}
  {@const rotation = valid ? calendar?.[mode.id] : null}
  <section class="circuit-mode" aria-labelledby={'circuit-' + mode.id}>
    <h2 id={'circuit-' + mode.id}>{mode.label}</h2>
    {#if !compact}<p>{mode.detail}</p>{/if}
    {#if rotation?.current.length}
      {#if !compact}<h3>Choix de la semaine</h3>{/if}
      <ul class="circuit-current">
        {#each rotation.rewards ?? rotation.current.map(name => ({ name })) as reward}
          <li>
            {#if onItem}
              <button type="button" class="circuit-item" onclick={() => onItem(reward)}>
                <RelicImage image={reward.image} fallback={reward.fallbackImage} size={66} />
                <strong>{reward.name}</strong>
                {#if reward.owned === true}<span>Possédé</span>{/if}
              </button>
            {:else}
            {#if reward.image || reward.fallbackImage}
              <RelicImage image={reward.image} fallback={reward.fallbackImage} size={48} />
            {/if}
            <strong>{reward.name}</strong>
            <span>{reward.owned === true ? 'Possédé' : reward.owned === false ? 'Non possédé' : 'Possession inconnue'}</span>
            {#if reward.masterable && onEquipment}
              <button type="button" aria-label={'Voir la fiche de ' + reward.name}
                onclick={() => onEquipment(reward)}>Fiche de maîtrise</button>
            {:else if reward.id && onSources}
              <button type="button" aria-label={'Voir les sources de ' + reward.name}
                onclick={() => onSources(reward)}>Sources dans le Wiki</button>
            {/if}
            {/if}
          </li>
        {/each}
      </ul>
      {#if rotation.weeks.length > 1}
        <details>
          <summary>Voir les prochaines semaines</summary>
          <table>
            <thead><tr><th scope="col">Semaine</th><th scope="col">Choix prévus</th></tr></thead>
            <tbody>{#each rotation.weeks.slice(1) as choices, index}
              <tr><th scope="row">{index === 0 ? 'Prochaine semaine' : 'Dans ' + (index + 1) + ' semaines'}</th>
                <td>{choices.join(' · ')}</td></tr>
            {/each}</tbody>
          </table>
          <p>Prévision fondée sur le cycle connu et les choix du dernier relevé.</p>
        </details>
      {:else}
        <p>Le relevé ne permet pas de confirmer la suite de la rotation.</p>
      {/if}
    {:else if valid}
      <p>Aucun choix disponible pour ce mode dans le relevé.</p>
    {/if}
  </section>
{/each}
{#if !compact}<p><a href="https://www.warframe.com/droptables" target="_blank" rel="noreferrer">Tables officielles des récompenses du Circuit</a></p>{/if}

<style>
  .circuit-mode { margin-block: 1.25rem; }
  .circuit-mode h3 { margin-block: .6rem .25rem; font-size: 1rem; }
  .circuit-current { display: flex; flex-wrap: wrap; gap: .4rem; margin-block: .4rem; padding: 0; list-style: none; }
  .circuit-current li { display: grid; align-content: start; gap: .25rem; min-inline-size: 7rem; border: 1px solid var(--border); background: var(--panel); padding: .3rem .6rem; border-radius: .4rem; }
  .circuit-current li:has(.circuit-item) { padding: 0; min-inline-size: 0; border: 0; background: transparent; }
  .circuit-item { display: grid; justify-items: center; gap: .2rem; inline-size: 7rem; block-size: 100%; padding: .45rem; }
  .circuit-item span { font-size: var(--type-small); color: var(--success); }
  .circuit-mode details { margin-block-start: .65rem; }
  .circuit-mode summary { cursor: pointer; }
  .circuit-mode table { inline-size: 100%; margin-block: .5rem; }
  .circuit-mode tbody th { font-weight: normal; }
</style>
