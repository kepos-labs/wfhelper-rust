<script>
  let { rotation, embedded = false } = $props();
  const date = new Intl.DateTimeFormat('fr-FR', { day: 'numeric', month: 'long', timeZone: 'UTC' });
  const kinds = { challenge: 'Défi', reward: 'Récompense', upgrade: 'Amélioration' };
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
    <dl>{#each rotation.days as day (day.date)}
      <dt>{date.format(day.date)}</dt>
      <dd><ul>{#each day.events as event}
        <li><strong>{kinds[event.kind]} · {event.title}</strong>{#if event.description} · {event.description}{/if}</li>
      {/each}</ul></dd>
    {/each}</dl>
  {/if}
{/snippet}

<style>
  details { margin-block-start: .45rem; }
  summary { cursor: pointer; }
  dt { font-weight: 650; margin-block-start: .35rem; }
  dd { margin-inline-start: .65rem; }
</style>
