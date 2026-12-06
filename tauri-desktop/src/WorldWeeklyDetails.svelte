<script>
  let { rotation } = $props();
  const date = new Intl.DateTimeFormat('fr-FR', { day: 'numeric', month: 'long', timeZone: 'UTC' });
  const kinds = { challenge: 'Défi', reward: 'Récompense', upgrade: 'Amélioration' };
</script>

{#if rotation?.floors?.length}
  <details>
    <summary>Voir les étages de Descendia</summary>
    <ol>{#each rotation.floors as floor (floor.index)}
      <li value={floor.index}>{floor.challenge}</li>
    {/each}</ol>
  </details>
{:else if rotation?.days?.length}
  <details>
    <summary>Voir le calendrier de 1999</summary>
    <dl>{#each rotation.days as day (day.date)}
      <dt>{date.format(day.date)}</dt>
      <dd><ul>{#each day.events as event}
        <li><strong>{kinds[event.kind]} · {event.title}</strong>{#if event.description} · {event.description}{/if}</li>
      {/each}</ul></dd>
    {/each}</dl>
  </details>
{/if}

<style>
  details { margin-block-start: .45rem; }
  summary { cursor: pointer; }
  dt { font-weight: 650; margin-block-start: .35rem; }
  dd { margin-inline-start: .65rem; }
</style>
