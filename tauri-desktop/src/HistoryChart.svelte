<script>
  import { labelStep, shortDate } from '../../src/lib/stats/chartData.ts';
  import { balanceTrace, chartScale, projectHistoryCounter, projectHistoryResources, summarizeHistoryCounter } from './historyChart.js';

  let { rows, resource = null, counter = null, icon, showBalance = true, showChange = true,
    onExpand, expanded = false, children, priorReading } = $props();
  const id = $props.id();
  let activeDate = $state(null);

  const model = $derived.by(() => {
    if (!counter) return projectHistoryResources(rows, resource[0], showBalance, showChange, priorReading);
    if (!showChange) return null;
    const series = projectHistoryCounter(rows, counter[0]);
    return series ? { ...series, bars: series.points, line: [], paths: [] } : null;
  });
  const heading = $derived(counter?.[1] ?? resource[1]);
  const total = $derived(counter && showChange ? summarizeHistoryCounter(rows, counter[0]) : null);
  const number = new Intl.NumberFormat('fr-FR');
  const shortNumber = new Intl.NumberFormat('fr-FR', { notation: 'compact', maximumFractionDigits: 1 });
  const dateFormat = new Intl.DateTimeFormat('fr-FR', { dateStyle: 'medium', timeZone: 'UTC' });
  const scale = $derived(model && chartScale(model, expanded));
  const trace = $derived(model ? balanceTrace(model) : []);
  const slots = $derived((model?.span ?? 0) + 1);
  const barWidth = $derived((800 - (slots > 120 ? 0 : (slots - 1) * 2)) / slots);
  const x = value => barWidth / 2 + value * (800 - barWidth) / 100;
  const samples = $derived.by(() => {
    const dates = new Map();
    for (const point of model?.bars ?? []) dates.set(point.date, { ...point, change: point.value });
    for (const point of model?.line ?? []) dates.set(point.date, { ...dates.get(point.date), ...point, balance: point.value });
    return [...dates.values()].sort((a, b) => a.x - b.x);
  });
  const active = $derived(samples.find(point => point.date === activeDate));
  const sampleIndex = $derived(Math.max(0, samples.findIndex(point => point.date === activeDate)));
  const labels = $derived.by(() => {
    if (!model) return [];
    if (!model.span) return [{ date: model.start, position: 50 }];
    const step = Math.max(labelStep(model.span), Math.ceil(model.span / 13));
    const start = Date.parse(model.start + 'T00:00:00Z');
    return Array.from({ length: Math.floor(model.span / step) + 1 }, (_, index) => ({
      date: new Date(start + index * step * 86_400_000).toISOString().slice(0, 10),
      position: index * step * 100 / model.span,
    }));
  });

  function pickSample(event) {
    const { left, width } = event.currentTarget.getBoundingClientRect();
    const position = (event.clientX - left) * 800 / width;
    let nearest = samples[0];
    for (const sample of samples) {
      if (Math.abs(x(sample.x) - position) < Math.abs(x(nearest.x) - position)) nearest = sample;
    }
    activeDate = Math.abs(x(nearest.x) - position) <= Math.max(4, barWidth / 2 + 1) ? nearest.date : null;
  }

  function sampleLabel(sample) {
    const day = dateFormat.format(new Date(sample.date + 'T00:00:00Z'));
    if (counter) return day + ' · ' + number.format(sample.change);
    const values = [];
    if (sample.balance != null) values.push('Solde ' + number.format(sample.balance));
    if (sample.change != null) values.push('Variation ' + number.format(sample.change));
    return [day, ...values].join(' · ');
  }
</script>

<figure class:expanded aria-labelledby={id + '-title'} data-history-chart={counter?.[0] ?? resource[0]}>
  <figcaption>
    <h2 id={id + '-title'}>{#if icon}<img src={icon} width="18" height="18" alt="">{/if}{heading}</h2>
    {#if total?.total != null}<span class="chart-total">{number.format(total.total)} au total</span>{/if}
    {@render children?.()}
    {#if onExpand}
      <button class="chart-expand" type="button" aria-label={'Agrandir ' + heading} title="Agrandir le graphique"
        onclick={onExpand}>⛶</button>
    {/if}
  </figcaption>
  {#if model}
    <div class="plot">
      <div class="axis-values" aria-label="Valeurs de l’axe vertical">
        {#each scale.ticks as tick, index (index)}
          <span style:top={scale.y(tick) / 1.6 + '%'} title={number.format(tick)}>{shortNumber.format(tick)}</span>
        {/each}
      </div>
      <div class="plot-body">
        <svg viewBox="0 0 800 160" preserveAspectRatio="none" aria-hidden="true"
          onpointermove={pickSample} onpointerdown={pickSample} onpointerleave={() => { activeDate = null; }}>
          {#each labels as label}
            <line class="axis guide" x1={x(label.position)} x2={x(label.position)} y1="0" y2="160" />
          {/each}
          {#each scale.ticks as tick, index (index)}
            <line class="axis" x1="0" x2="800" y1={scale.y(tick)} y2={scale.y(tick)} />
          {/each}
          {#if model.bars.length}
            {@const baseline = scale.y(0n)}
            <line class="axis zero" x1="0" x2="800" y1={baseline} y2={baseline} />
            {#each model.bars as point (point.date)}
              <rect class:negative={point.value < 0n} class:measured-zero={point.value === 0n}
                data-date={point.date} data-value={point.value.toString()}
                x={x(point.x) - barWidth / 2} y={Math.min(scale.y(point.value), baseline)}
                width={barWidth} height={Math.max(1, Math.abs(scale.y(point.value) - baseline))} />
            {/each}
          {/if}
          {#if trace.length > 1}
            <polyline points={trace.map(point => x(point.x) + ',' + scale.y(point.value)).join(' ')} />
          {/if}
          {#if active}
            <line class="axis sample-guide" x1={x(active.x)} x2={x(active.x)} y1="8" y2="152" />
          {/if}
        </svg>
        <div class="points" aria-hidden="true">
          {#each model.line as point (point.date)}
            <span style:left={x(point.x) / 8 + '%'} style:top={scale.y(point.value) / 1.6 + '%'}
              data-date={point.date} data-value={point.value.toString()}></span>
          {/each}
        </div>
        <div class="date-axis">
          {#each labels as label (label.date)}
            <time datetime={label.date} style:left={x(label.position) / 8 + '%'}
              title={dateFormat.format(new Date(label.date + 'T00:00:00Z'))}
              style:transform={'translateX(-' + label.position + '%)'}>
              {shortDate(label.date, 'fr-FR')}
            </time>
          {/each}
        </div>
        <input class="chart-scrubber" type="range" min="0" max={Math.max(1, samples.length - 1)}
          value={sampleIndex} aria-label={'Lire les relevés · ' + heading}
          aria-valuetext={sampleLabel(samples[sampleIndex])}
          onfocus={() => { activeDate = samples[sampleIndex].date; }}
          oninput={(event) => {
            const index = Math.min(samples.length - 1, event.currentTarget.valueAsNumber);
            activeDate = samples[index].date;
          }}
          onblur={() => { activeDate = null; }}>
        {#if active}
          <output class="chart-tooltip" style:left={Math.max(15, Math.min(85, active.x)) + '%'}>
            {sampleLabel(active)}
          </output>
        {/if}
      </div>
    </div>
  {:else}
    <p class="chart-empty">{!showChange && (counter || !showBalance) ? 'Aucune série sélectionnée.' : 'Aucune valeur connue pour cette période.'}</p>
  {/if}
</figure>

<style>
  figure { display: flex; flex-direction: column; min-inline-size: 0; min-block-size: 16rem; margin: 0; padding: .45rem .8rem .55rem; background: var(--panel); border: 1px solid var(--border); border-radius: .6rem; }
  figure.expanded { flex: 1; min-block-size: 0; border: 0; padding: .15rem .25rem; }
  .expanded figcaption { flex-wrap: wrap; margin-bottom: .5rem; }
  .expanded figcaption h2 { margin-right: auto; font-size: .85rem; text-transform: uppercase; }
  .expanded .axis-values { flex-basis: 60px; }
  .expanded .points span { width: 1rem; height: 1rem; border-width: 3px; }
  .expanded polyline { stroke-width: 2.5; opacity: .9; }
  figcaption { display: flex; align-items: center; gap: .45rem; min-block-size: 1.65rem; }
  figcaption h2 { display: flex; align-items: center; gap: .4rem; overflow-wrap: anywhere; margin: 0; color: var(--muted); font-size: .92rem; font-weight: 600; }
  figcaption img { flex: 0 0 18px; object-fit: contain; }
  .chart-total { color: var(--muted); font-size: .76rem; margin-inline-start: auto; }
  .chart-expand { flex-shrink: 0; margin-inline-start: auto; border: 0; background: transparent; padding: .12rem .35rem; color: var(--muted); font-size: 1.1rem; line-height: 1; }
  .chart-expand:hover, .chart-expand:focus-visible { color: var(--accent); background: var(--control); }
  .chart-empty { display: grid; flex: 1; place-items: center; text-align: center; margin: 0; color: var(--muted); font-size: .84rem; }
  .plot { display: flex; flex: 1; min-block-size: 0; margin-block-start: .2rem; }
  .plot-body { position: relative; display: flex; flex-direction: column; flex: 1; min-inline-size: 0; min-block-size: 0; }
  svg { display: block; flex: 1; inline-size: 100%; min-block-size: 8rem; }
  .expanded svg { min-block-size: 0; }
  .axis-values, .date-axis { display: flex; justify-content: space-between; font-variant-numeric: tabular-nums; color: var(--muted); font-size: .75rem; }
  .axis-values { position: relative; flex: 0 0 55px; margin-bottom: 1.3rem; }
  .axis-values span { position: absolute; right: .25rem; transform: translateY(-50%); }
  .date-axis { position: relative; height: 1.3rem; font-size: .68rem; }
  .date-axis time { position: absolute; white-space: nowrap; }
  .plot-body { container: graph / inline-size; }
  @container graph (width < 30rem) {
    .date-axis:has(time:nth-child(9)) time:nth-child(even) { display: none; }
  }
  @container graph (width < 15rem) {
    .date-axis time:nth-child(even) { display: none; }
    .date-axis:has(time:nth-child(9)) time:not(:nth-child(4n+1)) { display: none; }
  }
  .guide { opacity: .4; }
  .axis { stroke: var(--border); vector-effect: non-scaling-stroke; }
  .zero, .sample-guide { stroke: var(--muted); }
  .sample-guide { stroke-dasharray: 3 2; }
  rect { fill: var(--success); opacity: .8; }
  rect.negative { fill: var(--electron-danger, #c55664); }
  rect.measured-zero { fill: var(--muted); }
  .points { position: absolute; inset: 0 0 1.3rem; pointer-events: none; }
  .points span { position: absolute; transform: translate(-50%, -50%); width: .75rem; height: .75rem; border-radius: 50%; border: 2px solid currentColor; background: var(--panel); }
  polyline { fill: none; stroke: currentColor; opacity: .7; stroke-width: 1.5; vector-effect: non-scaling-stroke; }
  .chart-scrubber:not(:focus) { position: absolute; clip-path: inset(50%); inline-size: 1px; block-size: 1px; overflow: hidden; }
  .chart-scrubber:focus { position: absolute; z-index: 1; inset: auto .75rem .2rem; accent-color: var(--accent); background: var(--panel); }
  .chart-tooltip { position: absolute; inset-block-start: .25rem; transform: translateX(-50%); max-inline-size: min(90%, 22rem); padding: .25rem .4rem; background: var(--control); border: 1px solid var(--border); border-radius: .3rem; font-size: .76rem; overflow-wrap: anywhere; pointer-events: none; }
</style>
