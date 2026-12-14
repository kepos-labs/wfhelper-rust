<script>
  import {
    ARBI_SATURATION_THRESHOLD as threshold, bucketSuccessMixPct, dpmSeries, dronesPerRotation,
    formatClock, formatDuration, median, relativePerformanceHue, rotationClearCells,
    saturationAboveThresholdPct, thresholdHue, waveClearCells,
  } from '../../src/lib/arbi/arbiChartData.ts';
  import { computeCadence, hasCadenceData } from '../../src/lib/arbi/arbiCadence.ts';
  import { ARBI_DRY_WAIT_SEC, ARBI_PEAK_WINDOW_SEC, computeDroneCadence } from '../../src/lib/arbi/arbiDroneCadence.ts';

  let { stats, missionType, vitus } = $props();
  // The Rust projection discards free-text labels and can omit invalid series.
  const buckets = $derived.by(() => {
    const rows = stats.saturationBuckets ?? [];
    const total = rows.reduce((sum, row) => sum + row.seconds, 0);
    return rows.map(row => ({
      ...row,
      // arbiRunParser groups enemies by three, with a final open bucket at 27.
      label: row.minCount >= 27 ? `${row.minCount}+` : `${row.minCount}-${row.minCount + 2}`,
      pct: row.pct ?? (total > 0 ? row.seconds / total * 100 : 0),
    }));
  });
  const saturation = $derived(saturationAboveThresholdPct(buckets, threshold));
  const rotationsKnown = $derived(Array.isArray(stats.droneTimestamps) && Array.isArray(stats.rewardTimestamps));
  const counts = $derived(rotationsKnown ? dronesPerRotation(stats) : []);
  const low = $derived(counts.length ? Math.min(...counts) : 0);
  const high = $derived(counts.length ? Math.max(...counts) : 0);
  const average = values => values.reduce((sum, value) => sum + value, 0) / values.length;
  const series = $derived(rotationsKnown && (stats.preciseStartSec != null || stats.droneTimestamps.length || stats.lastActivitySec != null) ? dpmSeries(stats) : []);
  let tooltip = $state(null);

  // The graph uses the same margins and tick spacing as ArbiDpmChart.
  const chart = $derived.by(() => {
    if (series.length < 2) return null;
    const min = Math.floor(Math.min(...series));
    const max = Math.ceil(Math.max(...series));
    const range = max - min || 1;
    const y = value => 190 - (value - min) / range * 190;
    const target = range / 6;
    const magnitude = 10 ** Math.floor(Math.log10(Math.max(1, target)));
    const step = magnitude * [1, 2, 5, 10].find(mult => magnitude * mult >= target);
    const ticks = Array.from({ length: Math.floor((max - min) / step) + 1 }, (_, i) => min + i * step);
    const points = series.map((value, i) => ({ x: i / (series.length - 1) * 390, y: y(value), value }));
    return { points, ticks, y, avg: average(series), stride: Math.ceil(series.length / 12) };
  });

  // Old records have no pause tracking. Reward screens would look like dry spells.
  const tracked = $derived(Array.isArray(stats.droneTimestamps) && Array.isArray(stats.pauseIntervals) && hasCadenceData(stats));
  const cadence = $derived(tracked ? computeCadence(stats) : null);
  const waits = $derived(tracked ? computeDroneCadence(stats) : null);
  const kinds = {
    active: ['Activité', 'var(--success)'], dry: ['Sans drone', 'var(--warning)'],
    reward: ['Écran de récompense', 'var(--blue)'], gap: ['Pause inexpliquée', 'var(--dim)'],
  };
  const mode = $derived(missionType === 'defense' ? 'wave' : missionType === 'disruption' ? 'round' : 'rotation');
  const cells = $derived(mode !== 'rotation' ? waveClearCells(stats)
    : rotationsKnown && series.length ? rotationClearCells(stats) : []);
  const durations = $derived(cells.map(cell => cell.durationSec));
  const typical = $derived(mode === 'round' ? median(durations) : 0);
  const fastest = $derived(Math.min(...durations));
  const slowest = $derived(Math.max(...durations));
  const slowWave = 25;

  function tone(seconds) {
    if (mode === 'wave') return seconds > slowWave ? 'slow' : 'fast';
    if (mode === 'round' && typical > 0) {
      if (seconds > typical * 1.25) return 'slow';
      if (seconds < typical * .8) return 'fast';
    }
    return '';
  }

  function performanceColor(value, min, max) {
    const hue = min === max ? 120 : relativePerformanceHue(value, min, max);
    return `light-dark(hsl(${hue}, 100%, 30%), hsl(${hue}, 100%, 50%))`;
  }
</script>

{#snippet bars(rows)}
  <div class="bars">
    {#each rows as bucket, i}
      <div>
        <span>{bucket.label}</span>
        <div><div style:width={Math.min(100, bucket.pct) + '%'}
          style:background={`color-mix(in oklab, var(--success) ${bucketSuccessMixPct(i)}%, var(--danger))`}></div></div>
        <strong>{bucket.pct.toFixed(1)}%</strong>
      </div>
    {/each}
  </div>
{/snippet}

<div class="charts">
  {@render vitus?.()}
  <section>
    <h3>Saturation ennemie</h3>
    <p>Part du temps passé à chaque niveau de densité ennemie.</p>
    {#if buckets.some(bucket => bucket.seconds > 0)}
      {@render bars(buckets)}
      <div class="tile">
        Temps passé avec au moins {threshold} ennemis en vie
        <strong style:color={`color-mix(in oklab, var(--success) ${thresholdHue(saturation) / 1.2}%, var(--danger))`}>
          {saturation.toFixed(1)}%
        </strong>
      </div>
    {:else}<p class="empty">–</p>{/if}
  </section>

  <section>
    <h3>Drones par minute</h3>
    <p>Cadence par rotation et moyenne de la partie. La première rotation inclut la préparation.</p>
    {#if chart}
      {@const avgY = chart.y(chart.avg)}
      <svg viewBox="0 0 440 230" role="img" aria-label="Drones par minute à chaque rotation, {series.map(value => value.toFixed(1)).join(' · ')}">
        <g transform="translate(36,16)">
          {#each chart.ticks as tick}
            <line x2="390" y1={chart.y(tick)} y2={chart.y(tick)} stroke="currentColor" opacity=".1" />
            <text x="-6" y={chart.y(tick)} dy="3" text-anchor="end" fill="var(--dim)">{tick}</text>
          {/each}
          <polyline points={chart.points.map(p => p.x + ',' + p.y).join(' ')}
            fill="none" stroke="var(--accent)" stroke-width="2" stroke-linejoin="round" />
          <line x2="390" y1={avgY} y2={avgY} stroke="currentColor" stroke-dasharray="4" opacity=".8" />
          <text x="390" y={avgY - 6} text-anchor="end" fill="currentColor" font-size="12">Moy. {chart.avg.toFixed(1)}</text>
          {#each chart.points as point, i}
            {@const last = i === series.length - 1}
            <circle cx={point.x} cy={point.y} r="2.5" fill="var(--accent)" />
            <circle cx={point.x} cy={point.y} r="8" role="presentation" fill="transparent" style="cursor:pointer"
              onpointerenter={event => tooltip = { x: event.clientX, y: event.clientY, rotation: i + 1, value: point.value }}
              onpointerleave={() => tooltip = null} />
            {#if i === 0 || last || (i + 1) % chart.stride === 0}
              <text x={point.x} y="205" text-anchor={i === 0 ? 'start' : last ? 'end' : 'middle'} fill="var(--dim)">{i + 1}</text>
            {/if}
          {/each}
        </g>
      </svg>
      {#if tooltip}
        <div class="tooltip" style:left={tooltip.x + 14 + 'px'} style:top={tooltip.y - 34 + 'px'} aria-hidden="true">
          Rotation {tooltip.rotation} · {tooltip.value.toFixed(1)} drones/min
        </div>
      {/if}
    {:else}<p class="empty">–</p>{/if}
  </section>

  <section>
    <h3>Drones par rotation</h3>
    <p>Du rouge (minimum) au vert (maximum) selon le nombre de drones.</p>
    {#if counts.length}
      <div class="grid" data-arbi-rotation-grid>
        {#each counts as count, i}
          <strong title="Rotation {i + 1}" style:color={count === high ? 'light-dark(#087924, #00ff22)' : performanceColor(count, low, high)}>{count}</strong>
        {/each}
      </div>
      <p class="summary">Min. {low} · Moy. {average(counts).toFixed(1)} · Max. {high}</p>
    {:else}<p class="empty">–</p>{/if}
  </section>

  {#if cadence}
    <section class="timeline">
      <h3>Cadence</h3>
      <p>Répartition du temps entre activité des drones, écrans de récompense et pauses.</p>
      <div class="track" data-arbi-timeline>
        {#each cadence.segments as segment}
          <div style:flex={Math.max(segment.end - segment.start, .001)} style:background={kinds[segment.kind][1]}
            title="{kinds[segment.kind][0]} · {formatDuration(segment.end - segment.start)} · à {formatDuration(segment.start - cadence.startSec)} · {segment.drones} drones"></div>
        {/each}
      </div>
      <div class="legend">
        {#each Object.values(kinds) as [label, color]}
          <span><i style:background={color}></i>{label}</span>
        {/each}
      </div>
      <dl>
        <div>
          <dt>Plus longue attente</dt>
          {#if cadence.longestDry}
            <dd>{formatDuration(cadence.longestDry.end - cadence.longestDry.start)}</dd>
            à {formatDuration(cadence.longestDry.start - cadence.startSec)}
          {:else}<dd>–</dd>{/if}
        </div>
        <div><dt>Périodes sans drone</dt><dd>{cadence.drySpellCount}</dd>Seuil de {cadence.dryThresholdSec.toFixed(0)} s</div>
        <div>
          <dt>Minute la plus active</dt><dd>{cadence.busiestMinute?.drones ?? '–'}</dd>
          {#if cadence.busiestMinute}à {formatDuration(cadence.busiestMinute.start - cadence.startSec)}{/if}
        </div>
        <div><dt>Phase active</dt><dd>{(cadence.activeShare * 100).toFixed(1)}%</dd></div>
      </dl>
    </section>
  {/if}

  {#if waits && waits.totalWaitSec > 0}
    <section class="waits">
      <h3>Cadence des drones</h3>
      <p>Répartition du temps d’attente selon le délai entre deux drones.</p>
      <div data-arbi-drone-cadence>{@render bars(waits.buckets)}</div>
      <div class="tiles">
        <div class="tile">Attente ≥ {ARBI_DRY_WAIT_SEC} s<strong>{waits.dryPct.toFixed(1)}%</strong></div>
        <div class="tile">Pic sur {ARBI_PEAK_WINDOW_SEC} s<strong>{waits.peak?.drones ?? '–'}</strong>
          {#if waits.peak}à {formatClock(waits.peak.atSec)}{/if}
        </div>
      </div>
    </section>
  {/if}

  {#if cells.length}
    <section>
      {#if mode === 'wave'}
        <h3>Carte des vagues</h3>
        <p>Durée du combat par vague. Vert pour les vagues rapides, rouge pour les lentes.</p>
      {:else if mode === 'round'}
        <h3>Carte des manches</h3>
        <p>Durée de chaque manche par rapport à la médiane de la partie. Vert pour les rapides, rouge pour les lentes.</p>
      {:else}
        <h3>Carte des rotations</h3>
        <p>Durée entre deux récompenses, hors écrans de récompense.</p>
      {/if}
      <div class="grid map" data-arbi-clear-map>
        {#each cells as cell}
          {@const pct = cell.saturationPct?.toFixed(0)}
          <div class={tone(cell.durationSec)}
            style:color={mode === 'rotation' ? performanceColor(slowest - cell.durationSec, 0, slowest - fastest) : undefined}
            title="#{cell.index} · {formatClock(cell.durationSec)}{pct == null ? '' : ` · ${pct}% à ${threshold}+ ennemis`}">
            <strong>{formatClock(cell.durationSec)}</strong>
            <span>{pct == null ? '–' : pct + '%'}</span>
          </div>
        {/each}
      </div>
      <div class="legend">
        {#if mode === 'wave'}
          <span><i style="background:var(--success)"></i>≤ {slowWave} s</span>
          <span><i style="background:var(--danger)"></i>&gt; {slowWave} s</span>
        {:else}
          <span>Minimum {formatClock(fastest)} · Maximum {formatClock(slowest)}</span>
        {/if}
        <span>La seconde ligne indique la part du combat avec au moins {threshold} ennemis.</span>
      </div>
    </section>
  {/if}
</div>

<style>
  .charts {
    --danger: var(--electron-danger, light-dark(#9e3232, #f87171));
    --blue: var(--electron-blue, light-dark(#255e94, #60a5fa));
    --dim: light-dark(#576274, #8d9ab3);
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 1rem;
    font-size: var(--type-small);
    line-height: 1rem;
  }
  section {
    min-width: 0;
    padding: 1.25rem;
    background: var(--panel);
    border: 1px solid var(--border);
    border-radius: .62rem;
  }
  h3, dt { text-transform: uppercase; letter-spacing: .025em; }
  h3 { margin: 0; font-size: max(12px, .875rem); line-height: 1.25rem; font-weight: 600; color: var(--muted); }
  p { margin: .25rem 0 .75rem; color: var(--dim); }
  .summary { margin: .75rem 0 0; }
  .empty { margin: 0; padding: 1rem 0; text-align: center; font-size: max(12px, .875rem); }
  .bars, .grid { display: grid; gap: .375rem; }
  .bars > div { display: grid; grid-template-columns: 3rem 1fr 3rem; align-items: center; gap: .5rem; text-align: right; font-family: monospace; }
  .bars span, .tile { color: var(--muted); }
  .bars > div > div, .track { height: .875rem; overflow: hidden; background: var(--control); border-radius: .25rem; }
  .bars > div > div > div { height: 100%; border-radius: inherit; }
  .tiles { display: grid; grid-template-columns: repeat(2, 1fr); gap: .75rem; }
  .tile { margin-top: 1rem; padding: .625rem .75rem; background: var(--control); border: 1px solid var(--border); border-radius: .42rem; }
  .tile strong { display: block; margin-top: .125rem; font-size: 1.5rem; line-height: 2rem; }
  .tile strong, dd { color: light-dark(#232937, #e8e4dc); }
  svg { width: 100%; display: block; font: var(--type-caption) monospace; }
  .tooltip { position: fixed; z-index: 500; pointer-events: none; white-space: nowrap; padding: .25rem .625rem; background: var(--control); border: 1px solid var(--border); border-radius: .28rem; }
  .grid { grid-template-columns: repeat(auto-fill, minmax(2.25rem, 1fr)); }
  .grid > * { display: flex; flex-direction: column; align-items: center; justify-content: center; height: 2.25rem; background: var(--control); border-radius: .25rem; }
  .timeline { grid-column: 1 / -1; }
  .track { display: flex; height: 1.5rem; border: 1px solid var(--border); }
  .track div { min-width: 2px; }
  .legend { display: flex; flex-wrap: wrap; gap: .25rem .75rem; color: var(--dim); font-size: var(--type-small); margin-top: .75rem; }
  .timeline .legend { margin-top: .5rem; column-gap: 1rem; }
  .legend span { display: inline-flex; gap: .375rem; align-items: center; }
  i { width: .5rem; height: .5rem; border-radius: 50%; }
  dl { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: .625rem 1rem; margin: 1rem 0 0; color: var(--dim); }
  dd { margin: .125rem 0; font-size: max(12px, .875rem); font-weight: bold; line-height: 1.25rem; }
  .waits { grid-column-start: 1; }
  .map { grid-template-columns: repeat(auto-fill, minmax(3.25rem, 1fr)); font-family: monospace; }
  .map > div { height: 2.75rem; border: 1px solid var(--border); line-height: 1.25; }
  .map span { font-size: var(--type-caption); opacity: .7; }
  .map .fast { color: var(--success); }
  .map .slow { color: var(--danger); }
  .map .fast, .map .slow {
    border-color: color-mix(in oklab, currentColor 50%, transparent);
    background: color-mix(in oklab, currentColor 15%, transparent);
  }
  @media (min-width: 40rem) { dl { grid-template-columns: repeat(4, minmax(0, 1fr)); } }
  @media (min-width: 80rem) { .charts { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
</style>
