<script>
  import { BAR_H, BAR_H_EXPAND, labelStep, shortDate } from '../../src/lib/stats/chartData.ts';
  import { balanceTrace, chartScale, visibleChart } from './historyChart.js';

  let { rows, resource = null, counter = null, icon, showBalance = true, showChange = true,
    onExpand, expanded = false, children, priorReading } = $props();
  const id = $props.id();
  let activeDate = $state(null);

  const model = $derived(visibleChart(rows, resource?.[0], counter?.[0], showBalance, showChange, expanded, priorReading));
  const key = $derived(counter?.[0] ?? resource[0]);
  const plotHeight = $derived(expanded ? BAR_H_EXPAND : BAR_H);
  const heading = $derived(counter?.[1] ?? resource[1]);
  const number = new Intl.NumberFormat('fr-FR');
  const decimal = new Intl.NumberFormat('fr-FR', { minimumFractionDigits: 1, maximumFractionDigits: 1 });
  function axisLabel(value) {
    const magnitude = value < 0n ? -value : value;
    if (magnitude >= 1_000_000n) return decimal.format(Number(value) / 1_000_000) + 'M';
    if (magnitude >= 1_000n) return decimal.format(Number(value) / 1_000) + 'K';
    return number.format(value);
  }
  const dateFormat = new Intl.DateTimeFormat('fr-FR', { dateStyle: 'medium', timeZone: 'UTC' });
  const scale = $derived(model && chartScale(model, expanded));
  const y = value => scale.y(value) / 160 * plotHeight;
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
    if (!samples.length) return;
    const { left, width } = event.currentTarget.getBoundingClientRect();
    const position = (event.clientX - left) * 800 / width;
    let nearest = samples[0];
    for (const sample of samples) {
      if (Math.abs(x(sample.x) - position) < Math.abs(x(nearest.x) - position)) nearest = sample;
    }
    activeDate = Math.abs(x(nearest.x) - position) <= Math.max(6 * 800 / width, barWidth / 2 + 1) ? nearest.date : null;
  }

  function sampleLabel(sample) {
    const day = dateFormat.format(new Date(sample.date + 'T00:00:00Z'));
    if (counter) return day + ' · ' + number.format(sample.change);
    const values = [];
    if (sample.balance != null) values.push('Solde ' + number.format(sample.balance));
    if (sample.change != null) values.push('Variation ' + (sample.change > 0n ? '+' : '') + number.format(sample.change));
    return [day, ...values].join(' · ');
  }
</script>

<figure class:expanded aria-labelledby={id + '-title'} data-history-chart={key}>
  <figcaption>
    <h2 id={id + '-title'}>{#if icon}<img src={icon} width="20" height="20" alt="">{/if}{heading}</h2>
    {@render children?.()}
    {#if onExpand}
      <button data-stats-expand={key} class="chart-expand" type="button" aria-label={'Agrandir ' + heading} title="Agrandir le graphique"
        onclick={onExpand}>⛶</button>
    {/if}
  </figcaption>
  {#if model}
    <div class="plot">
      <div class="axis-values" aria-label="Valeurs de l’axe vertical">
        {#each scale.ticks as tick, index (index)}
          <span style:top={scale.y(tick) / 1.6 + '%'} title={number.format(tick)}>{axisLabel(tick)}</span>
        {/each}
      </div>
      <div class="plot-body">
        <svg data-stats-chart={expanded ? undefined : key} data-stats-chart-expanded={expanded ? key : undefined}
          viewBox="0 0 800 {plotHeight}" preserveAspectRatio="none" aria-hidden="true"
          onpointermove={pickSample} onpointerdown={pickSample} onpointerleave={() => { activeDate = null; }}>
          {#each labels.slice(1) as label}
            <line class="axis guide" x1={x(label.position) - barWidth / 2} x2={x(label.position) - barWidth / 2} y1="0" y2={plotHeight} />
          {/each}
          {#each scale.ticks as tick, index (index)}
            <line class="axis" x1="0" x2="800" y1={y(tick)} y2={y(tick)} />
          {/each}
          {#if model.bars.length}
            {@const baseline = y(0n)}
            <line class="axis zero" x1="0" x2="800" y1={baseline} y2={baseline} />
            {#each model.bars as point (point.date)}
              <rect class:negative={point.value < 0n} class:measured-zero={point.value === 0n}
                data-date={point.date} data-value={point.value.toString()} data-stats-date={point.date} data-stats-value={point.value.toString()}
                x={x(point.x) - barWidth / 2} y={Math.min(y(point.value), baseline)}
                rx="1" width={barWidth} height={Math.abs(y(point.value) - baseline)} />
            {/each}
          {/if}
          {#if trace.length > 1}
            <polyline points={trace.map(point => x(point.x) + ',' + y(point.value)).join(' ')} />
          {/if}
          {#if active}
            <line class="axis sample-guide" x1={x(active.x)} x2={x(active.x)} y1="0" y2={plotHeight} />
          {/if}
        </svg>
        <div class="points" aria-hidden="true">
          {#each model.markers as point (point.date)}
            <span class="dot" class:highlight={activeDate === point.date}
              style:left={x(point.x) / 8 + '%'} style:top={scale.y(point.value) / 1.6 + '%'}
              data-stats-point={key} data-stats-date={point.date}
              data-date={point.date} data-value={point.value.toString()}></span>
            {#if !expanded && trace.length === 1}
              <span class="single" class:flip={point.x > 50} data-stats-single-point
                style:left={x(point.x) / 8 + '%'} style:top={scale.y(point.value) / 1.6 + '%'}>
                {axisLabel(point.value)}
              </span>
            {/if}
          {/each}
        </div>
        <div class="date-axis">
          {#each labels as label (label.date)}
            <time datetime={label.date} style:left={x(label.position) / 8 + '%'}
              title={dateFormat.format(new Date(label.date + 'T00:00:00Z'))}
              style:transform={'translateX(-' + (label.position === 0 ? 20 : label.position === 100 ? 80 : 50) + '%)'}>
              {shortDate(label.date, 'fr-FR')}
            </time>
          {/each}
        </div>
        {#if samples.length}
          <input class="chart-scrubber" type="range" min="0" max={Math.max(1, samples.length - 1)}
            value={sampleIndex} aria-label={'Lire les relevés · ' + heading}
            aria-valuetext={sampleLabel(samples[sampleIndex])}
            onfocus={() => { activeDate = samples[sampleIndex].date; }}
            oninput={(event) => {
              const index = Math.min(samples.length - 1, event.currentTarget.valueAsNumber);
              activeDate = samples[index].date;
            }}
            onblur={() => { activeDate = null; }}>
        {/if}
        {#if active}
          <output class="chart-tooltip" class:flip={active.x > 50} style:left={x(active.x) / 8 + '%'}>
            {sampleLabel(active)}
          </output>
        {/if}
      </div>
    </div>
  {:else}
    <p class="chart-empty">Aucune activité sur cette période.</p>
  {/if}
</figure>

<style>
  figure { display: flex; flex-direction: column; min-inline-size: 0; block-size: max(240px, 16rem); margin: 0; padding: 6px 13px 8px; background: var(--panel); border: 1px solid var(--border); border-radius: .6rem; }
  figure.expanded { block-size: auto; flex: 1; min-block-size: 0; border: 0; padding: .15rem .25rem; }
  .expanded figcaption { flex-wrap: wrap; margin-bottom: .5rem; }
  .expanded figcaption h2 { margin-right: auto; font-size: var(--type-small); text-transform: uppercase; }
  .expanded .axis-values { flex-basis: 60px; }
  .expanded .dot { width: 1rem; height: 1rem; border-width: 3px; }
  .expanded polyline { stroke-width: 2.5; opacity: .9; }
  figcaption { display: flex; align-items: center; gap: .45rem; min-block-size: 1.65rem; }
  figcaption h2 { display: flex; align-items: center; gap: .4rem; overflow-wrap: anywhere; margin: 0; color: var(--muted); font-size: max(14px, .92rem); font-weight: 500; }
  figcaption img { flex: 0 0 20px; object-fit: contain; opacity: .85; }
  .chart-expand { flex-shrink: 0; margin-inline-start: auto; border: 0; background: transparent; padding: 4px 8px; opacity: .6; color: var(--muted); font-size: 18px; line-height: 1; }
  .chart-expand:hover, .chart-expand:focus-visible { opacity: 1; color: var(--accent); background: var(--control); }
  .chart-empty { display: grid; flex: 1; place-items: center; text-align: center; margin: 0; color: var(--muted); font-size: var(--type-small); }
  .plot { display: flex; flex: 1; min-block-size: 0; margin-block-start: 4px; }
  .plot-body { position: relative; display: flex; flex-direction: column; flex: 1; min-inline-size: 0; min-block-size: 0; }
  svg { display: block; flex: 1; inline-size: 100%; min-block-size: 8rem; }
  .expanded svg { min-block-size: 0; }
  .axis-values, .date-axis { display: flex; justify-content: space-between; font-variant-numeric: tabular-nums; color: var(--muted); font-size: var(--type-caption); }
  .axis-values { position: relative; flex: 0 0 55px; margin-bottom: 1.3rem; }
  .axis-values span { position: absolute; right: .25rem; transform: translateY(-50%); }
  .date-axis { position: relative; height: 1.3rem; font-size: var(--type-caption); }
  .date-axis time { position: absolute; white-space: nowrap; }
  .plot-body { container: graph / inline-size; }
  @container graph (width < 30rem) {
    .date-axis:has(time:nth-child(9)) time:nth-child(even) { display: none; }
  }
  @container graph (width < 15rem) {
    .date-axis time:nth-child(even) { display: none; }
    .date-axis:has(time:nth-child(9)) time:not(:nth-child(4n+1)) { display: none; }
  }
  .axis { stroke: light-dark(rgb(0 0 0 / .12), rgb(255 255 255 / .12)); }
  .guide { opacity: .5; }
  .zero { stroke: var(--border); stroke-width: .5; }
  .sample-guide { stroke: var(--muted); vector-effect: non-scaling-stroke; }
  .sample-guide { stroke-dasharray: 3 2; }
  rect { fill: var(--success); opacity: .75; }
  rect.negative { fill: var(--electron-danger, #c55664); }
  rect.measured-zero { fill: var(--muted); }
  .points { position: absolute; inset: 0 0 1.3rem; pointer-events: none; }
  .dot { position: absolute; transform: translate(-50%, -50%); width: .75rem; height: .75rem; border-radius: 50%; border: 2px solid color-mix(in srgb, currentColor 80%, transparent); background: var(--panel); }
  .dot.highlight { scale: 1.35; transform-origin: 0 0; border-color: currentColor; box-shadow: 0 0 6px currentColor; }
  .single { position: absolute; transform: translate(8px, -50%); font-size: var(--type-caption); color: var(--muted); white-space: nowrap; }
  .single.flip { transform: translate(calc(-100% - 8px), -50%); }
  polyline { fill: none; stroke-linejoin: round; stroke-linecap: round; stroke: currentColor; opacity: .7; stroke-width: 1.5; vector-effect: non-scaling-stroke; }
  .chart-scrubber:not(:focus) { position: absolute; clip-path: inset(50%); inline-size: 1px; block-size: 1px; overflow: hidden; }
  .chart-scrubber:focus { position: absolute; z-index: 1; inset: auto .75rem .2rem; accent-color: var(--accent); background: var(--panel); }
  .chart-tooltip { position: absolute; inset-block-start: .25rem; transform: translateX(-5%); inline-size: max-content; max-inline-size: min(51%, 22rem); padding: .25rem .4rem; background: var(--control); border: 1px solid var(--border); border-radius: .3rem; font-size: var(--type-small); overflow-wrap: anywhere; pointer-events: none; }
  .chart-tooltip.flip { transform: translateX(-95%); }
</style>
