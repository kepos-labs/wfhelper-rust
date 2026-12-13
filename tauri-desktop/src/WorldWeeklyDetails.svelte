<script>
  import RelicImage from './RelicImage.svelte';

  let { rotation, embedded = false, onItem } = $props();
  const date = new Intl.DateTimeFormat('fr-FR', { day: 'numeric', month: 'long', timeZone: 'UTC' });
</script>

{#if embedded}
  {@render contents()}
{:else if rotation?.floors?.length || rotation?.days?.length}
  <details>
    <summary>{rotation.floors?.length ? 'Voir les étages de Descendia' : 'Voir le calendrier de 1999'}</summary>
    {@render contents()}
  </details>
{/if}

{#snippet contents()}
  {#if rotation?.floors?.length}
    <ol>{#each rotation.floors as floor (floor.index)}
      <li value={floor.index}>{floor.challenge}</li>
    {/each}</ol>
  {:else if rotation?.days?.length}
    <dl class="calendar-days">{#each rotation.days as day (day.date)}
      {@const upgrades = day.events.filter(event => event.kind === 'upgrade')}
      <dt>{day.number == null ? date.format(day.date) : 'Jour ' + day.number}</dt>
      <dd>
        {#each day.events as event}
          {#if event.kind === 'reward'}
            {#if event.item && onItem}
              <button type="button" class="calendar-reward" onclick={() => onItem(event.item)}>
                {#if event.item.image || event.item.fallbackImage}
                  <RelicImage image={event.item.image} fallback={event.item.fallbackImage} size={30} />
                {/if}
                <span>{event.title}</span>
              </button>
            {:else}<span class="calendar-reward">{event.title}</span>{/if}
          {:else if event.kind === 'challenge'}
            <p>{event.title}</p>
            {#if event.description}<p class="calendar-description">{event.description}</p>{/if}
          {/if}
        {/each}
        {#if upgrades.length}<p>Choisir une amélioration · {upgrades.map(event => event.title).join(' · ')}</p>{/if}
      </dd>
    {/each}</dl>
  {/if}
{/snippet}

<style>
  details { margin-block-start: .45rem; }
  summary { cursor: pointer; }
  .calendar-days { color: var(--muted); font-size: var(--type-small); margin-block: .4rem; }
  .calendar-days dt { font-size: var(--type-caption); font-weight: 700; margin-block-start: .35rem; letter-spacing: .06em; text-transform: uppercase; }
  .calendar-days dd { display: flex; flex-direction: column; align-items: flex-start; gap: .2rem; margin: .2rem 0 0; }
  .calendar-days p { margin: 0; }
  .calendar-description { font-size: var(--type-caption); }
  .calendar-reward { display: inline-flex; align-items: center; gap: .4rem; padding: .18rem .4rem; border: 1px solid var(--border); border-radius: .4rem; color: inherit; background: var(--panel); }
  button.calendar-reward:hover { border-color: var(--accent); }
</style>
