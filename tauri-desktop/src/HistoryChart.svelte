<script>
  import { projectHistoryChart, projectHistoryCounter, summarizeHistoryCounter } from './historyChart.js';

  let { rows, resource = null, metric = 'delta', counter = null } = $props();
  const id = $props.id();
  const dailyTotal = $derived(counter ? summarizeHistoryCounter(rows, counter[0]) : null);
  const model = $derived(counter ? projectHistoryCounter(rows, counter[0]) : projectHistoryChart(rows, resource[0], metric));
  const heading = $derived(counter?.[1] ?? `${metric === 'delta' ? 'Variation' : 'Solde'} · ${resource[1]}`);
  const number = new Intl.NumberFormat('fr-FR');
  const x = value => 12 + value * 7.76;
  const y = value => 8 + value * 1.44;
  const barWidth = $derived(Math.min(22, 590 / ((model?.span ?? 0) + 1)));
</script>

<figure aria-labelledby={id + '-title'} aria-describedby={id + '-details'}>
  <figcaption>
    <h2 id={id + '-title'}>{heading}</h2>
    {#if model}
      <p id={id + '-details'}>
        {#if dailyTotal}
          <strong>{number.format(dailyTotal.total)}</strong> au total sur {number.format(dailyTotal.known)} jour(s) renseigné(s).
        {:else}
          {model.points.length === 1 ? '1 valeur connue' : `${model.points.length} valeurs connues`}.
        {/if}
        Le tableau ci-dessous contient les valeurs par date.
      </p>
    {:else}
      <p id={id + '-details'}>Aucune valeur connue pour cette période.</p>
    {/if}
  </figcaption>
  {#if model}
    <div class="plot">
      <div class="axis-values" class:constant={model.high === model.low} aria-label="Valeurs de l’axe vertical">
        <span>{number.format(model.high)}</span>
        {#if model.high !== model.low}<span>{number.format(model.low)}</span>{/if}
      </div>
      <div class="plot-body">
        <svg viewBox="0 0 800 160" preserveAspectRatio="none" aria-hidden="true">
          <line class="axis" x1="0" x2="800" y1={y(0)} y2={y(0)} />
          <line class="axis" x1="0" x2="800" y1={y(100)} y2={y(100)} />
          {#if metric === 'delta' || counter}
            {@const baseline = y(model.zero)}
            <line class="axis zero" x1="0" x2="800" y1={baseline} y2={baseline} />
            {#each model.points as point (point.date)}
              <rect class:negative={point.value < 0n} x={x(point.x) - barWidth / 2}
                y={Math.min(y(point.y), baseline)} width={barWidth} height={Math.max(1, Math.abs(y(point.y) - baseline))} />
            {/each}
          {:else}
            {#each model.paths as path (path[0].date)}
              {#if path.length > 1}
                <polyline points={path.map(point => `${x(point.x)},${y(point.y)}`).join(' ')} />
              {/if}
            {/each}
            {#each model.points as point (point.date)}
              <circle cx={x(point.x)} cy={y(point.y)} r="3" />
            {/each}
          {/if}
        </svg>
        <div class="date-axis">
          <time datetime={model.start}>{model.start}</time>
          {#if model.start !== model.end}<time datetime={model.end}>{model.end}</time>{/if}
        </div>
      </div>
    </div>
  {/if}
</figure>

<style>
  figure { margin: 1rem 0; padding: 1rem; background: var(--panel); border: 1px solid var(--border); border-radius: 8px; }
  figcaption p { font-size: .88rem; }
  .plot { display: flex; gap: .55rem; margin-top: .75rem; }
  .plot-body { flex: 1; min-width: 0; }
  svg { display: block; width: 100%; height: 10rem; }
  .axis-values, .date-axis { display: flex; justify-content: space-between; font-variant-numeric: tabular-nums; color: var(--muted); font-size: .8rem; }
  .axis-values { flex-direction: column; height: 10rem; text-align: end; padding-block: .2rem; }
  .axis-values.constant { justify-content: center; }
  .date-axis { padding-inline: .5rem; }
  .axis { stroke: var(--border); vector-effect: non-scaling-stroke; }
  .zero { stroke: var(--muted); }
  rect, circle { fill: var(--accent); }
  rect.negative { fill: var(--warning); }
  polyline { fill: none; stroke: var(--accent); stroke-width: 2; vector-effect: non-scaling-stroke; }
</style>
