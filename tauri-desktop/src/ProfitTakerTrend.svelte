<script>
  import { profitTakerMetrics } from './profitTakerComparison.js';
  import { profitTakerTrend } from './profitTakerTrend.js';

  let { runs, onSelect } = $props();
  const id = $props.id();
  let enabled = $state(profitTakerMetrics.map(([key]) => key));
  let selection = $state('');
  const chart = $derived(profitTakerTrend(runs, enabled));
  const selected = $derived(chart.runs.find(run => run.id === selection));
  const clock = new Intl.DateTimeFormat('fr-FR', { dateStyle: 'medium', timeStyle: 'short' });
  const seconds = new Intl.NumberFormat('fr-FR', { maximumFractionDigits: 2 });
  const colors = {
    duration: '#8fd7ff', flight: '#f1b666', shield: '#b5a7f9', leg: '#80dec8', body: '#f1999d', pylon: '#bfc6d6',
  };
  const x = value => 14 + value * 772;
  const y = value => 140 - value / chart.ceiling * 124;
  const time = value => `${seconds.format(value)} s`;

  function toggle(key) {
    enabled = enabled.includes(key) ? enabled.filter(value => value !== key) : [...enabled, key];
  }
</script>

<section class="trend" aria-labelledby={id + '-title'}>
  <h2 id={id + '-title'}>Évolution des chronos Profit-Taker</h2>
  <p>{chart.runs.length} parties retenues par les filtres et les critères de chronométrage.</p>
  <div class="trend-controls" role="group" aria-label="Chronos affichés">
    {#each profitTakerMetrics as [key, label] (key)}
      <button type="button" aria-pressed={enabled.includes(key)} onclick={() => toggle(key)}>
        <span class="swatch" style:background={colors[key]} aria-hidden="true"></span>{label}
      </button>
    {/each}
  </div>
  {#if chart.runs.length && chart.series.length}
    <figure>
      <figcaption class="sr-only">Évolution par date en secondes. Les valeurs sont disponibles dans le sélecteur de partie.</figcaption>
      <div class="axis"><span>{time(chart.ceiling)}</span><span>0 s</span></div>
      <svg viewBox="0 0 800 150" preserveAspectRatio="none" aria-hidden="true">
        <line x1="0" x2="800" y1={y(0)} y2={y(0)} />
        {#each chart.series as series (series.key)}
          <polyline stroke={colors[series.key]}
            points={series.points.map(point => `${x(point.x)},${y(point.seconds)}`).join(' ')} />
          {#each series.points as point (point.id)}
            <circle cx={x(point.x)} cy={y(point.seconds)} r={point.id === selected?.id ? 4 : 2}
              fill={colors[series.key]} />
          {/each}
        {/each}
      </svg>
      <div class="axis"><time datetime={new Date(chart.min).toISOString()}>{clock.format(chart.min)}</time>
        {#if chart.max !== chart.min}<time datetime={new Date(chart.max).toISOString()}>{clock.format(chart.max)}</time>{/if}
      </div>
    </figure>
    <div class="trend-controls">
      <label for={id + '-run'}>Partie à inspecter</label>
      <select id={id + '-run'} bind:value={selection}>
        <option value="">Choisir une partie</option>
        {#each chart.runs as run (run.id)}
          <option value={run.id}>{clock.format(run.date)} · {time(run.duration)}</option>
        {/each}
      </select>
      <button type="button" disabled={!selected} onclick={() => selected && onSelect(selected.id)}>Ouvrir cette partie</button>
    </div>
    {#if selected}
      <dl class="trend-values" aria-label="Chronos de la partie sélectionnée">
        {#each profitTakerMetrics as [key, label] (key)}
          <div><dt>{label}</dt><dd>{time(key === 'duration' ? selected.duration : selected.timings[key])}</dd></div>
        {/each}
      </dl>
    {/if}
  {:else}
    <p>{chart.runs.length ? 'Sélectionne un chrono à afficher.' : 'Aucune partie exploitable dans ce périmètre.'}</p>
  {/if}
</section>

<style>
  .trend { margin-block: 1rem; }
  .trend-controls, .trend-values, .axis { display: flex; flex-wrap: wrap; align-items: center; gap: .55rem; }
  .axis { justify-content: space-between; color: var(--muted); font-variant-numeric: tabular-nums; }
  .swatch { display: inline-block; inline-size: .55rem; block-size: .55rem; border-radius: 50%; margin-inline-end: .4rem; }
  figure { margin: .65rem 0; }
  svg { display: block; width: 100%; height: 10rem; }
  svg line { stroke: var(--border); }
  polyline { fill: none; stroke-width: 1.6; vector-effect: non-scaling-stroke; }
  .trend-values div { min-inline-size: 4.75rem; }
  .trend-values dd { margin: .25rem 0; font-variant-numeric: tabular-nums; }
</style>
