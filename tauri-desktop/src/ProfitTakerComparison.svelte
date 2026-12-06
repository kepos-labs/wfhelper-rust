<script>
  import { profitTakerBaselines, profitTakerComparison } from './profitTakerComparison.js';

  let { run, rows, duration } = $props();
  const id = $props.id();
  const date = new Intl.DateTimeFormat('fr-FR', { dateStyle: 'medium', timeStyle: 'medium' });
  const difference = new Intl.NumberFormat('fr-FR', { signDisplay: 'exceptZero', maximumFractionDigits: 2 });
  let baselineId = $state('');
  const choices = $derived(profitTakerBaselines(rows, run));
  const baseline = $derived(choices.find(row => row.id === baselineId));
  const comparison = $derived(profitTakerComparison(run, baseline));
</script>

{#if choices.length}
  <div class="profit-taker-comparison">
    <label for={id}>Comparer avec une partie de référence</label>
    <select {id} value={baseline?.id ?? ''} onchange={(event) => { baselineId = event.currentTarget.value; }}>
      <option value="">Choisir une partie</option>
      {#each choices as choice (choice.id)}
        <option value={choice.id}>{date.format(choice.date)} · {duration(choice.duration)}</option>
      {/each}
    </select>
    <p>{run.squad_size ? `${run.squad_size} joueur(s) relevé(s) dans chaque partie.` : 'Taille d’équipe inconnue pour ces parties.'}</p>
    {#if comparison.length}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex (Scrollable table needs a keyboard focus target.) -->
      <div class="profit-taker-table" role="region" aria-label="Écarts des chronos de Profit-Taker" tabindex="0">
        <table>
          <caption class="sr-only">Partie sélectionnée et partie de référence</caption>
          <thead><tr><th scope="col">Mesure</th><th scope="col">Cette partie</th><th scope="col">Référence</th><th scope="col">Écart</th></tr></thead>
          <tbody>{#each comparison as row (row.label)}
            <tr>
              <th scope="row">{row.label}</th><td>{duration(row.current)}</td><td>{duration(row.previous)}</td>
              <td>{row.difference === null ? '—' : `${difference.format(row.difference)} s`}</td>
            </tr>
          {/each}</tbody>
        </table>
      </div>
      <p>Un écart négatif indique un temps plus court que la référence.</p>
    {/if}
  </div>
{/if}

<style>
  .profit-taker-comparison { display: grid; justify-items: start; gap: .35rem; margin-block: .8rem; }
  .profit-taker-comparison select { max-inline-size: 100%; }
  .profit-taker-table { max-inline-size: 100%; max-block-size: 45vh; overflow: auto; }
  table { min-inline-size: 26rem; border-collapse: separate; border-spacing: 0; }
  th, td { padding: .3rem .6rem; border-block-end: 1px solid var(--border); text-align: start; white-space: nowrap; }
  thead { position: sticky; inset-block-start: 0; z-index: 1; background: var(--panel); }
  tbody th { position: sticky; inset-inline-start: 0; background: var(--panel); }
</style>
