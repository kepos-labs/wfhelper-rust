<script>
  let { label, done, total, inProgress = 0, display, tone = 'success' } = $props();
  const known = $derived(done != null && total != null);
  const percent = $derived(known && total > 0 ? Math.max(0, Math.min(100, 100 * done / total)) : 0);
  const progress = $derived(total > 0 ? Math.max(0, Math.min(100 - percent, 100 * inProgress / total)) : 0);
  const percentText = $derived(known ? `${percent.toFixed(1)}%` : '—');
</script>

<div class="category-progress" class:category-ring={display === 'rings'} data-display={display}
  data-mastery-breakdown-row={label}>
  {#if display === 'rings'}
    <div class="ring" data-breakdown-progress>
      <svg viewBox="0 0 60 60" aria-hidden="true">
        <circle cx="30" cy="30" r="25" fill="none" stroke="var(--mastery-track)" stroke-width="4" />
        <circle cx="30" cy="30" r="25" fill="none" stroke="var(--mastery-blue)" stroke-width="4"
          pathLength="100" stroke-dasharray="100" stroke-dashoffset={100 - percent} stroke-linecap="round"
          transform="rotate(-90 30 30)" />
        <text x="30" y="34" text-anchor="middle">{percentText}</text>
      </svg>
    </div>
  {/if}
  <span class="category-name" data-breakdown-category>{label}</span>
  <span class="category-count" data-breakdown-count>
    {done ?? '—'}/{total ?? '—'}{#if known} <small class:sr-only={display === 'rings'}>({percentText})</small>{/if}
  </span>
  {#if known && total > 0}
    <progress class="sr-only" aria-label={label} value={done} max={total}></progress>
  {/if}
  {#if display === 'bars'}
    <div class="bar" data-breakdown-progress>
      <svg viewBox="0 0 100 1" preserveAspectRatio="none" aria-hidden="true">
        <rect class={tone} x="0" y="0" width={percent} height="1" />
        <rect class="in-progress" x={percent} y="0" width={progress} height="1" />
      </svg>
    </div>
  {/if}
</div>

<style>
  .category-progress { min-inline-size: 0; }
  .category-progress:not(.category-ring) {
    grid-column: 1 / -1;
    display: grid;
    grid-template-columns: subgrid;
    align-items: center;
    gap: .375rem .75rem;
  }
  .category-name, .category-count { font-size: max(13px, .92rem); line-height: 1.4; font-weight: 500; color: var(--mastery-secondary); }
  .category-name { min-inline-size: 0; }
  .category-count { white-space: nowrap; font-variant-numeric: tabular-nums; }
  .category-count small { margin-inline-start: .25em; font-size: max(12px, .9em); color: var(--muted); }
  .bar { grid-column: 1 / -1; min-inline-size: 0; }
  .bar svg { display: block; inline-size: 100%; block-size: .375rem; border-radius: 999px; background: var(--mastery-track); }
  .success { fill: var(--success); }
  .info { fill: var(--mastery-blue); }
  .accent { fill: var(--accent); }
  .in-progress { fill: var(--warning); opacity: .6; }
  .category-ring { display: flex; flex-direction: column; align-items: center; gap: .375rem; padding-block: .5rem; text-align: center; }
  .category-ring .category-name { color: inherit; font-size: max(12px, .875rem); font-weight: 600; }
  .ring { margin-block-end: .25rem; }
  .ring svg { display: block; inline-size: 5rem; block-size: 5rem; }
  .ring text { fill: currentColor; font: 700 12px var(--mastery-display); }
  @media (min-width: 640px) {
    .bar { grid-column: auto; }
  }
</style>
