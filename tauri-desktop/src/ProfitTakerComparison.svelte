<script>
  import { profitTakerBaselines, profitTakerComparison, profitTakerPersonalBest } from './profitTakerComparison.js';

  let { run, rows, duration } = $props();
  const id = $props.id();
  const date = new Intl.DateTimeFormat('fr-FR', { dateStyle: 'medium', timeStyle: 'medium' });
  const difference = new Intl.NumberFormat('fr-FR', { signDisplay: 'exceptZero', minimumFractionDigits: 3, maximumFractionDigits: 3 });
  const percent = new Intl.NumberFormat('fr-FR', { style: 'percent', signDisplay: 'exceptZero', maximumFractionDigits: 1 });
  let baselineId = $state('');
  const ranks = $derived(profitTakerPersonalBest(rows, run).filter(rank => rank.poolSize > 1));
  const choices = $derived(profitTakerBaselines(rows, run));
  const baseline = $derived(choices.find(row => row.id === baselineId));
  const comparison = $derived(profitTakerComparison(run, baseline));
</script>

{#if ranks.length}
  <details class="profit-taker-comparison">
    <summary>Records personnels · {ranks[0].rank} / {ranks[0].poolSize} au total</summary>
    <p>{run.squad_size} joueur(s) relevé(s) par partie. Classement dans l’historique chargé.</p>
    <!-- svelte-ignore a11y_no_noninteractive_tabindex (Scrollable table needs a keyboard focus target.) -->
    <div class="profit-taker-table" role="region" aria-label="Classements des chronos personnels" tabindex="0">
      <table>
        <caption class="sr-only">Classements des chronos personnels</caption>
        <thead><tr><th scope="col">Mesure</th><th scope="col">Cette partie</th><th scope="col">Rang</th><th scope="col">Écart relatif</th></tr></thead>
        <tbody>
          {#each ranks as rank (rank.label)}
            <tr>
              <th scope="row">{rank.label}</th><td>{duration(rank.current)}</td>
              <td>{rank.rank} / {rank.poolSize}{#if rank.rank === 1} · Record{/if}</td>
              <td>{rank.change === null ? '—' : `${percent.format(rank.change)} · ${rank.reference}`}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  </details>
{:else if run.timings?.exclusion === null && run.squad_size == null}
  <p>Le nombre de joueurs relevés est inconnu. Cette partie n’a pas de référence de comparaison.</p>
{/if}

{#if choices.length}
  <div class="profit-taker-comparison">
    <label for={id}>Comparer avec une partie de référence</label>
    <select {id} value={baseline?.id ?? ''} onchange={(event) => { baselineId = event.currentTarget.value; }}>
      <option value="">Choisir une partie</option>
      {#each choices as choice (choice.id)}
        <option value={choice.id}>{date.format(choice.date)} · {duration(choice.duration)}</option>
      {/each}
    </select>
    <p>{run.squad_size} joueur(s) relevé(s) dans chaque partie.</p>
    {#if comparison.length}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex (Scrollable table needs a keyboard focus target.) -->
      <div class="profit-taker-table" role="region" aria-label="Écarts des chronos de Profit-Taker" tabindex="0">
        <table>
          <caption class="sr-only">Partie sélectionnée et partie de référence</caption>
          <thead><tr><th scope="col">Mesure</th><th scope="col">Cette partie</th><th scope="col">Référence</th><th scope="col">Écart (s)</th><th scope="col">Écart (%)</th></tr></thead>
          <tbody>{#each comparison as row (row.label)}
            <tr>
              <th scope="row">{row.label}</th><td>{duration(row.current)}</td><td>{duration(row.previous)}</td>
              <td>{row.difference === null ? '—' : `${difference.format(row.difference)} s`}</td>
              <td>{row.relative === null ? '—' : percent.format(row.relative)}</td>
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
