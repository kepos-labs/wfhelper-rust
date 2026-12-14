<script>
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { marketChart } from './marketChart.js';

  let { slug, offerRank } = $props();
  let history = $state.raw(null);
  let busy = $state(false);
  let error = $state('');
  let period = $state('days_90');
  let chartWidth = $state(0);
  let hovered = $state(null);
  let showCandles = $state(false);
  let showChannel = $state(true);
  const candleLabels = ['Ouverture', 'Clôture', 'Minimum', 'Maximum'];
  const channelLabels = ['Borne basse', 'Borne haute'];
  let series = $state({ median: true, moving_average: true, average_price: false });

  const day = new Intl.DateTimeFormat('fr-FR', { day: 'numeric', month: 'short' });
  const hour = new Intl.DateTimeFormat('fr-FR', { day: 'numeric', hour: '2-digit', minute: '2-digit' });
  const date = new Intl.DateTimeFormat('fr-FR', { dateStyle: 'short', timeStyle: 'short' });
  const number = new Intl.NumberFormat('fr-FR', { maximumFractionDigits: 2 });
  const left = 52;
  const right = 14;
  const priceTop = 20;
  const priceHeight = 300;
  const priceBase = priceTop + priceHeight;
  const volumeTop = priceBase + 30;
  const volumeHeight = 96;
  const volumeBase = volumeTop + volumeHeight;
  const height = volumeBase + 26;
  const tracks = [
    { key: 'median', label: 'Médiane', color: 'var(--accent)' },
    { key: 'moving_average', label: 'Moyenne mobile', color: 'var(--electron-blue, var(--accent))' },
    { key: 'average_price', label: 'Prix moyen', color: 'var(--electron-danger, var(--warning))' },
  ];
  const width = $derived(Math.max(480, chartWidth || 900));
  const observations = $derived(history?.[period] ?? []);
  const ranks = $derived.by(() => {
    const values = new Set([...(history?.days_90 ?? []), ...(history?.hours_48 ?? [])]
      .map(point => point.rank ?? null));
    if (offerRank != null) values.add(offerRank);
    return [...values].sort((a, b) => (a ?? Infinity) - (b ?? Infinity));
  });
  // Keep the choice across periods. A new offer filter resets it without refetching.
  let selectedRank = $derived(offerRank ?? ranks[0]);
  const points = $derived(observations.filter(point => (point.rank ?? null) === selectedRank));
  const availableTracks = $derived(tracks.filter(track => points.some(point => point[track.key] != null)));
  const model = $derived(buildPlot(points, width, availableTracks));
  const hoveredPoint = $derived(hovered == null ? null : points[hovered]);
  const cursorX = $derived(model.positions[hovered] ?? 0);

  async function load() {
    if (busy || history) return;
    busy = true;
    error = '';
    try { history = await invoke('market_closed_history', { slug }); }
    catch (reason) { error = String(reason); }
    finally { busy = false; }
  }

  onMount(() => { void load(); });

  function pickPeriod(value) {
    period = value;
    hovered = null;
  }

  function buildPlot(points, width, displayedTracks) {
    if (!points.length) return { paths: [], bars: [], positions: [], priceTicks: [], volumeTicks: [], labels: [] };
    const plotWidth = width - left - right;
    const barWidth = Math.max(1, Math.min(18, plotWidth / Math.max(1, points.length - 1) - 2));
    const candleWidth = Math.max(3, barWidth * .6);
    const inset = Math.max(barWidth, candleWidth) / 2;
    const plot = marketChart(points, displayedTracks.map(track => track.key), {
      left: left + inset, right: width - right - inset, priceTop, priceBase, volumeHeight,
    });
    const { high, low, peak: maximumVolume, positions } = plot;
    const priceTicks = Array.from({ length: 5 }, (_, i) => ({
      y: priceTop + i * priceHeight / 4, value: high - i * (high - low) / 4,
    }));
    const volumeTicks = maximumVolume ? [maximumVolume, maximumVolume / 2, 0].map((value, i) => ({ y: volumeTop + i * volumeHeight / 2, value }))
      : [{ y: volumeBase, value: 0 }];
    const labelCount = Math.min(points.length, Math.max(2, Math.floor(plotWidth / 135)));
    const labels = Array.from({ length: labelCount }, (_, step) => {
      const index = labelCount === 1 ? 0 : Math.round(step * (points.length - 1) / (labelCount - 1));
      return { x: positions[index], time: points[index].time, anchor: step === 0 ? 'start' : step === labelCount - 1 ? 'end' : 'middle' };
    });
    return {
      paths: plot.lines, bars: plot.volume, barWidth,
      candles: plot.candles, bands: plot.bands, candleWidth,
      positions, priceTicks, volumeTicks, labels,
    };
  }

  function trackPointer(event) {
    const localX = event.clientX - event.currentTarget.getBoundingClientRect().left;
    hovered = model.positions.reduce((nearest, point, index) =>
      Math.abs(point - localX) < Math.abs(model.positions[nearest] - localX) ? index : nearest, 0);
  }
</script>

<section class="market-history" aria-label="Historique des ventes">
  <div class="history-filters">
    <div class="history-filter">
      <span>Période</span>
      <div class="history-tabs" role="group" aria-label="Période">
        <button type="button" aria-pressed={period === 'hours_48'} onclick={() => pickPeriod('hours_48')}>48 heures</button>
        <button type="button" aria-pressed={period === 'days_90'} onclick={() => pickPeriod('days_90')}>90 jours</button>
      </div>
    </div>
    {#if ranks.length > 1}
      <div class="history-filter">
        <span>Rang</span>
        <div class="history-tabs" role="group" aria-label="Rang">
          {#each ranks as value (value)}
            <button type="button" aria-pressed={selectedRank === value}
              onclick={() => { selectedRank = value; hovered = null; }}>{value == null ? 'Non renseigné' : 'Rang ' + value}</button>
          {/each}
        </div>
      </div>
    {/if}
  </div>

  {#if busy}
    <p class="history-feedback" role="status">Chargement des ventes conclues…</p>
  {:else if error}
    <div class="history-feedback">
      <p class="history-error" role="alert">{error}</p>
      <button type="button" onclick={load}>Réessayer</button>
    </div>
  {:else if points.length}
    <fieldset class="history-series">
      <legend class="sr-only">Séries de prix</legend>
      {#if model.candles.length}
        <label><input type="checkbox" bind:checked={showCandles} />
          <span class="candle-key" aria-hidden="true"></span>Chandeliers</label>
      {/if}
      {#each availableTracks as track (track.key)}
        <label><input type="checkbox" bind:checked={series[track.key]} />
          <span class="history-key" style:--series-color={track.color} aria-hidden="true"></span>{track.label}
        </label>
      {/each}
      {#if model.bands.length}
        <label><input type="checkbox" bind:checked={showChannel} />
          <span class="channel-key" aria-hidden="true"></span>Canal de Donchian</label>
      {/if}
    </fieldset>
    <div class="history-chart">
      <div bind:clientWidth={chartWidth}>
      <!-- svelte-ignore a11y_no_static_element_interactions (Hover observations have an equivalent data table.) -->
      <div class="history-plot" style:width={width + 'px'} onpointermove={trackPointer} onpointerleave={() => { hovered = null; }}>
        <svg {width} {height} viewBox={'0 0 ' + width + ' ' + height} role="img"
          aria-label="Prix des ventes conclues en platines et volume des échanges">
          <text x={left} y={priceTop - 7}>Platines</text>
          <text x={left} y={volumeTop - 7}>Volume</text>
          {#each model.priceTicks as tick}
            <line class="history-gridline" x1={left} y1={tick.y} x2={width - right} y2={tick.y} />
            <text x={left - 8} y={tick.y + 4} text-anchor="end">{number.format(tick.value)}</text>
          {/each}
          {#each model.volumeTicks as tick}
            <text x={left - 8} y={tick.y + 4} text-anchor="end">{number.format(tick.value)}</text>
          {/each}
          <path class="history-axis" d={'M' + left + ',' + priceTop + 'V' + priceBase + 'H' + (width - right)
            + 'M' + left + ',' + volumeTop + 'V' + volumeBase + 'H' + (width - right)} />
          {#each model.bars as bar}
            <rect class="history-volume" x={bar.x - model.barWidth / 2} y={volumeBase - bar.height} width={model.barWidth} height={bar.height} />
          {/each}
          {#if showChannel}
            {#each model.bands as band}
              <polygon class="history-channel" points={band} fill="var(--market-info)" opacity=".1" />
            {/each}
          {/if}
          {#if showCandles}
            {#each model.candles as candle}
              {@const tone = candle.rising ? 'var(--success)' : 'var(--market-danger)'}
              <line x1={candle.x} x2={candle.x} y1={candle.top} y2={candle.bottom} stroke={tone} />
              <rect class="history-candle" x={candle.x - model.candleWidth / 2} y={candle.body}
                width={model.candleWidth} height={candle.height} fill={tone} />
            {/each}
          {/if}
          {#each model.paths as line (line.key)}
            {#if series[line.key]}
              {@const color = tracks.find(track => track.key === line.key).color}
              {#each line.segments as segment}
                {#if segment.length > 1}
                  <polyline points={segment.map(point => point.join(',')).join(' ')}
                    fill="none" stroke={color} stroke-width={line.key === 'median' ? 3 : 2}
                    stroke-linejoin="round" stroke-linecap="round" />
                {:else}
                  <circle cx={segment[0][0]} cy={segment[0][1]} r="2" fill={color} />
                {/if}
              {/each}
            {/if}
          {/each}
          {#each model.labels as label}
            <text x={label.x} y={height - 7} text-anchor={label.anchor}>{(period === 'hours_48' ? hour : day).format(label.time)}</text>
          {/each}
          {#if hoveredPoint}
            <line class="history-hover-guide" x1={model.positions[hovered]} y1={priceTop} x2={model.positions[hovered]} y2={volumeBase} />
          {/if}
        </svg>
        {#if hoveredPoint}
          <div class="history-tooltip" style:left={cursorX <= width / 2 ? cursorX + 12 + 'px' : null}
            style:right={cursorX > width / 2 ? width - cursorX + 12 + 'px' : null} aria-hidden="true">
            <strong>{date.format(hoveredPoint.time)}</strong>
            {#if showCandles && hoveredPoint.candle}
              {#each hoveredPoint.candle as price, i}
                <span>{candleLabels[i]} · {number.format(price)} pl</span>
              {/each}
            {/if}
            {#if showChannel && model.bands.length && hoveredPoint.channel}
              {#each hoveredPoint.channel as price, i}
                <span>{channelLabels[i]} · {number.format(price)} pl</span>
              {/each}
            {/if}
            {#each tracks as track (track.key)}
              {#if series[track.key] && hoveredPoint[track.key] != null}
                <span>{track.label} · {number.format(hoveredPoint[track.key])} pl</span>
              {/if}
            {/each}
            {#if hoveredPoint.volume != null}<span>Volume · {number.format(hoveredPoint.volume)}</span>{/if}
          </div>
        {/if}
      </div>
      </div>
    </div>
    <details class="history-observations">
      <summary>Données du graphique</summary>
      <!-- svelte-ignore a11y_no_noninteractive_tabindex (keyboard access to the named scroll region) -->
      <div class="inventory-table" role="region" aria-label="Observations des ventes" tabindex="0">
        <table>
          <thead><tr><th scope="col">Date</th><th scope="col">Prix médian</th><th scope="col">Moyenne mobile</th><th scope="col">Prix moyen</th><th scope="col">Volume</th>
            {#if showCandles && model.candles.length}{#each candleLabels as label}<th scope="col">{label}</th>{/each}{/if}
            {#if showChannel && model.bands.length}{#each channelLabels as label}<th scope="col">{label}</th>{/each}{/if}
          </tr></thead>
          <tbody>
            {#each [...points].reverse() as point (point.time)}
              <tr>
                <th scope="row">{date.format(point.time)}</th>
                <td>{number.format(point.median)} pl</td>
                <td>{point.moving_average == null ? '—' : number.format(point.moving_average) + ' pl'}</td>
                <td>{point.average_price == null ? '—' : number.format(point.average_price) + ' pl'}</td>
                <td>{point.volume === null ? '—' : number.format(point.volume)}</td>
                {#if showCandles && model.candles.length}
                  {#each candleLabels as _, i}<td>{point.candle ? number.format(point.candle[i]) + ' pl' : '—'}</td>{/each}
                {/if}
                {#if showChannel && model.bands.length}
                  {#each channelLabels as _, i}<td>{point.channel ? number.format(point.channel[i]) + ' pl' : '—'}</td>{/each}
                {/if}
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    </details>
  {:else}
    <p class="history-feedback" role="status">{selectedRank != null ? 'Aucune vente conclue au rang ' + selectedRank + ' sur cette période.' : 'Aucune vente conclue sur cette période.'}</p>
  {/if}
</section>

<style>
  .market-history { display: grid; gap: .75rem; min-inline-size: 0; }
  .history-filters, .history-tabs { display: flex; flex-wrap: wrap; align-items: end; gap: .375rem; }
  .history-filters { gap: .5rem 1rem; }
  .history-filter { display: grid; gap: .25rem; color: var(--market-muted); font-size: var(--type-small); text-transform: uppercase; letter-spacing: .05em; }
  .history-tabs button {
    border: 1px solid transparent;
    border-radius: .42rem;
    padding: .5rem .75rem;
    background: var(--control);
    color: var(--market-muted);
    font: 500 var(--type-small)/1.5 var(--market-font-display);
    letter-spacing: .03em;
  }
  .history-tabs button[aria-pressed=true] {
    border-color: var(--accent);
    background: var(--market-accent-soft);
    color: var(--accent);
  }
  .history-tabs button:hover { color: var(--accent); }
  .history-series { display: flex; flex-wrap: wrap; gap: .375rem 1rem; border: 0; margin: 0; padding: 0; font-size: var(--type-small); color: var(--market-muted); }
  .history-series label { display: inline-flex; align-items: center; gap: .375rem; min-block-size: 24px; cursor: pointer; }
  .history-series input { accent-color: var(--accent); }
  .candle-key { width: .5rem; height: .625rem; background: var(--success); }
  .channel-key { width: 1rem; height: .625rem; background: var(--market-info); opacity: .4; }
  .history-key { inline-size: 1rem; block-size: 2px; border-radius: 999px; background: var(--series-color); }
  .history-chart {
    min-inline-size: 0;
    overflow: auto;
    border: 1px solid var(--market-border);
    border-radius: .75rem;
    padding: .75rem;
    background: var(--panel);
  }
  .history-plot { position: relative; }
  .history-chart svg { display: block; color: var(--market-muted); }
  .history-chart text { fill: currentColor; font-size: var(--type-small); }
  .history-gridline, .history-axis, .history-hover-guide { stroke: currentColor; stroke-width: 1; }
  .history-gridline { opacity: .14; }
  .history-axis { fill: none; opacity: .45; }
  .history-hover-guide { opacity: .6; stroke-dasharray: 4 3; }
  .history-volume { fill: var(--market-info); opacity: .65; }
  .history-tooltip {
    position: absolute;
    inset-block-start: 1.5rem;
    display: grid;
    gap: .15rem;
    inline-size: 165px;
    padding: .5rem .65rem;
    border: 1px solid var(--market-border);
    border-radius: .42rem;
    background: var(--control);
    color: var(--market-muted);
    font-size: var(--type-small);
    pointer-events: none;
  }
  .history-tooltip strong { color: inherit; }
  .history-feedback {
    margin: 0;
    padding: 1.5rem 1rem;
    border: 1px dashed var(--market-border);
    border-radius: .75rem;
    background: var(--panel);
    color: var(--market-muted);
    font-size: max(12px, .875rem);
    text-align: center;
  }
  .history-error { margin-block-start: 0; color: var(--market-danger); }
  .history-observations summary { cursor: pointer; color: var(--market-muted); font-size: max(12px, .875rem); }
  .inventory-table { max-block-size: 19rem; overflow: auto; }
</style>
