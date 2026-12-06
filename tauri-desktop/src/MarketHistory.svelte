<script>
  import { invoke } from '@tauri-apps/api/core';
  import { marketChart } from './marketChart.js';

  let { slug } = $props();
  let history = $state.raw(null);
  let busy = $state(false);
  let error = $state('');
  let period = $state('days_90');
  let rank = $state(null);
  let chart = $state(null);
  let showMedian = $state(true);
  let showMovingAverage = $state(true);
  let showAverage = $state(false);
  const date = new Intl.DateTimeFormat('fr-FR', { dateStyle: 'short', timeStyle: 'short' });
  const number = new Intl.NumberFormat('fr-FR', { maximumFractionDigits: 2 });
  const ranks = $derived([...new Set((history?.[period] ?? []).map(point => point.rank))]);
  const selectedRank = $derived(ranks.includes(rank) ? rank : ranks[0]);
  const points = $derived((history?.[period] ?? []).filter(point => point.rank === selectedRank));
  const series = $derived([
    showMedian && 'median', showMovingAverage && 'moving_average', showAverage && 'average_price',
  ].filter(Boolean));
  const colors = { median: '#438fbc', moving_average: '#d8a443', average_price: '#b88de3' };

  async function load() {
    if (busy || history) return;
    busy = true;
    error = '';
    try { history = await invoke('market_closed_history', { slug }); }
    catch (reason) { error = String(reason); }
    finally { busy = false; }
  }

  $effect(() => {
    if (!chart || !points.length) return;
    const context = chart.getContext('2d');
    if (!context) return;
    const { width, height } = chart;
    const data = marketChart(points, series, width, height);
    context.clearRect(0, 0, width, height);
    context.fillStyle = '#6e8198';
    const barWidth = Math.min(7, (width - 20) / points.length * .7);
    for (const { x, y, height } of data.volume) context.fillRect(x - barWidth / 2, y, barWidth, height);
    context.lineWidth = 2.5;
    for (const { key, segments } of data.lines) {
      context.strokeStyle = context.fillStyle = colors[key];
      context.setLineDash(key === 'moving_average' ? [6, 4] : key === 'average_price' ? [2, 4] : []);
      context.beginPath();
      for (const [[x, y], ...tail] of segments) {
        if (!tail.length) context.fillRect(x - 2, y - 2, 4, 4);
        context.moveTo(x, y);
        for (const point of tail) context.lineTo(...point);
      }
      context.stroke();
    }
  });
</script>

<details class="market-trade-sheet" ontoggle={(event) => {
  if (event.currentTarget.open && !error) load();
}}>
  <summary>Historique des ventes</summary>
  {#if busy}
    <p role="status">Chargement des ventes conclues…</p>
  {:else if error}
    <p role="alert">{error}</p>
    <button type="button" onclick={load}>Réessayer</button>
  {:else if history}
    <div class="history-filters">
      <label>Période
        <select aria-label="Période" bind:value={period}>
          <option value="hours_48">48 heures</option>
          <option value="days_90">90 jours</option>
        </select>
      </label>
      {#if ranks.some(value => value !== null)}
        <label>Rang
          <select aria-label="Rang" value={selectedRank ?? ''} onchange={(event) => {
            rank = event.currentTarget.value === '' ? null : Number(event.currentTarget.value);
          }}>
            {#each ranks as value (value)}
              <option value={value ?? ''}>{value ?? 'Non renseigné'}</option>
            {/each}
          </select>
        </label>
      {/if}
    </div>
    {#if points.length}
      <fieldset class="history-series">
        <legend>Séries de prix</legend>
        <label><input type="checkbox" bind:checked={showMedian} /> Médiane</label>
        {#if points.some(point => point.moving_average != null)}
          <label><input type="checkbox" bind:checked={showMovingAverage} /> Moyenne mobile</label>
        {/if}
        {#if points.some(point => point.average_price != null)}
          <label><input type="checkbox" bind:checked={showAverage} /> Prix moyen</label>
        {/if}
      </fieldset>
      <figure>
        <figcaption>Prix des ventes conclues (platines) et volume (barres)</figcaption>
        <canvas bind:this={chart} width="900" height="220" aria-hidden="true"></canvas>
      </figure>
      <details>
        <summary>Données du graphique</summary>
        <!-- svelte-ignore a11y_no_noninteractive_tabindex (keyboard access to the named scroll region) -->
        <div class="inventory-table" role="region" aria-label="Observations des ventes" tabindex="0">
          <table>
            <thead><tr><th scope="col">Date</th><th scope="col">Prix médian</th><th scope="col">Moyenne mobile</th><th scope="col">Prix moyen</th><th scope="col">Volume</th></tr></thead>
            <tbody>
              {#each [...points].reverse() as point (point.time)}
                <tr>
                  <th scope="row">{date.format(point.time)}</th>
                  <td>{number.format(point.median)} pl</td>
                  <td>{point.moving_average == null ? '—' : number.format(point.moving_average) + ' pl'}</td>
                  <td>{point.average_price == null ? '—' : number.format(point.average_price) + ' pl'}</td>
                  <td>{point.volume === null ? '—' : number.format(point.volume)}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      </details>
    {:else}
      <p role="status">Aucune vente conclue sur cette période.</p>
    {/if}
  {/if}
</details>

<style>
  .market-trade-sheet { margin-block: .7rem; }
  summary { cursor: pointer; }
  .history-filters { display: flex; flex-wrap: wrap; gap: .75rem; margin-block: .75rem; }
  .history-filters label { display: flex; align-items: center; gap: .5rem; }
  .history-series { display: flex; flex-wrap: wrap; gap: .8rem; border: 0; padding: 0; }
  .history-series label { display: inline-flex; align-items: center; min-block-size: 44px; cursor: pointer; }
  .history-series input { accent-color: var(--accent); }
  figure { margin: .75rem 0; }
  canvas { display: block; width: 100%; height: auto; }
  .inventory-table { max-block-size: 19rem; overflow: auto; }
  thead { position: sticky; inset-block-start: 0; background: var(--panel); }
</style>
