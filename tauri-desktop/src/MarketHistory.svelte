<script>
  import { invoke } from '@tauri-apps/api/core';

  let { slug } = $props();
  let history = $state.raw(null);
  let busy = $state(false);
  let error = $state('');
  let period = $state('days_90');
  let rank = $state(null);
  let chart = $state(null);
  const date = new Intl.DateTimeFormat('fr-FR', { dateStyle: 'short', timeStyle: 'short' });
  const number = new Intl.NumberFormat('fr-FR', { maximumFractionDigits: 2 });
  const ranks = $derived([...new Set((history?.[period] ?? []).map(point => point.rank))]);
  const selectedRank = $derived(ranks.includes(rank) ? rank : ranks[0]);
  const points = $derived((history?.[period] ?? []).filter(point => point.rank === selectedRank));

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
    const start = points[0].time;
    const end = points.at(-1).time;
    const prices = points.map(point => point.median);
    const low = Math.min(...prices);
    const high = Math.max(...prices);
    const coordinate = (point) => [
      end === start ? width / 2 : 10 + (width - 20) * (point.time - start) / (end - start),
      high === low ? height / 2 : height - 12 - (height - 24) * (point.median - low) / (high - low),
    ];
    context.clearRect(0, 0, width, height);
    context.strokeStyle = context.fillStyle = '#438fbc';
    context.lineWidth = 3;
    context.beginPath();
    points.forEach((point, index) => {
      const [x, y] = coordinate(point);
      if (index === 0) context.moveTo(x, y);
      else context.lineTo(x, y);
    });
    context.stroke();
    for (const point of points) {
      const [x, y] = coordinate(point);
      context.fillRect(x - 2, y - 2, 4, 4);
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
        <select bind:value={period}>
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
      <figure>
        <figcaption>Prix médian des ventes conclues, en platines</figcaption>
        <canvas bind:this={chart} width="900" height="180" aria-hidden="true"></canvas>
      </figure>
      <details>
        <summary>Données du graphique</summary>
        <!-- svelte-ignore a11y_no_noninteractive_tabindex (keyboard access to the named scroll region) -->
        <div class="inventory-table" role="region" aria-label="Observations des ventes" tabindex="0">
          <table>
            <thead><tr><th scope="col">Date</th><th scope="col">Prix médian</th><th scope="col">Volume</th></tr></thead>
            <tbody>
              {#each [...points].reverse() as point (point.time)}
                <tr>
                  <th scope="row">{date.format(point.time)}</th>
                  <td>{number.format(point.median)} pl</td>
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
  figure { margin: .75rem 0; }
  canvas { display: block; width: 100%; height: auto; }
  .inventory-table { max-block-size: 19rem; overflow: auto; }
  thead { position: sticky; inset-block-start: 0; background: var(--panel); }
</style>
