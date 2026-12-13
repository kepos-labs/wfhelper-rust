<script>
  import { FLOW_SLOT, FLOW_BAR, FLOW_HEIGHT, flowAxis, flowBarX, flowBarHeight } from '../../src/lib/stats/chartData.ts';

  let { rows, daily = false } = $props();
  const heading = $derived(daily ? 'Échanges des dix derniers jours' : 'Solde de platine par mois');
  const today = $derived(daily ? rows.at(-1) : null);
  const number = new Intl.NumberFormat('fr-FR');
  const signed = new Intl.NumberFormat('fr-FR', { signDisplay: 'exceptZero' });
  const month = new Intl.DateTimeFormat('fr-FR', { month: 'short', timeZone: 'UTC' });
  const day = new Intl.DateTimeFormat('fr-FR', { month: 'short', day: 'numeric', timeZone: 'UTC' });
  const step = $derived(daily ? 2 : Math.max(1, Math.ceil(rows.length / 12)));
  let selected = $state(null);
  const active = $derived(rows.findIndex(row => row.period === selected));
  const bars = $derived(rows.map(row => ({
    // Keep exact integers for all amounts. Only SVG coordinates use floating point.
    income: Number(daily ? row.received : row.balance > 0n ? row.balance : 0n),
    expense: Number(daily ? row.spent : row.balance < 0n ? -row.balance : 0n),
  })));
  const axis = $derived(flowAxis(rows.length,
    bars.reduce((max, bar) => Math.max(max, bar.income), 0),
    bars.reduce((max, bar) => Math.max(max, bar.expense), 0)));

  function label(period) {
    if (daily) return day.format(new Date(period + 'T00:00:00Z'));
    return month.format(new Date(period + '-01T00:00:00Z')) + (period.endsWith('-01') ? ' ' + period.slice(2, 4) : '');
  }

  function describe(row) {
    const date = daily ? label(row.period) : month.format(new Date(row.period + '-01T00:00:00Z')) + ' ' + row.period.slice(0, 4);
    return date + ' · Reçu ' + number.format(row.received) + ' p · Dépensé ' + number.format(row.spent)
      + ' p · Solde ' + signed.format(row.balance) + ' p' + (daily ? ' · ' + row.transactions + ' transaction(s)' : '');
  }

  function inspect(event) {
    const box = event.currentTarget.getBoundingClientRect();
    const index = Math.floor((event.clientX - box.left) * rows.length / box.width);
    selected = rows[Math.max(0, Math.min(index, rows.length - 1))]?.period;
  }
</script>

<section aria-label={heading} class:daily>
  <h2>{heading}{#if today}<span>Aujourd’hui</span>{/if}</h2>
  {#if today}
    <dl>
      <div class="positive"><dt>Ventes</dt><dd>{today.sales}</dd></div>
      <div class="negative"><dt>Achats</dt><dd>{today.purchases}</dd></div>
      {#if today.swaps}<div><dt>Trocs</dt><dd>{today.swaps}</dd></div>{/if}
      <div><dt>Solde</dt><dd class="profit" class:negative={today.balance < 0n} class:positive={today.balance >= 0n}>{signed.format(today.balance)}</dd></div>
    </dl>
  {/if}
  {#if axis.span > 0}
    <div class="plot">
      <svg viewBox={'0 0 ' + axis.width + ' ' + FLOW_HEIGHT} preserveAspectRatio="none" aria-hidden="true"
        onpointermove={inspect} onpointerdown={inspect} onpointerleave={() => { selected = null; }}>
        <line x1="0" x2={axis.width} y1={axis.zeroY} y2={axis.zeroY} stroke="var(--border)" stroke-width=".5" />
        {#each bars as bar, index}
          {@const x = flowBarX(index)}
          {#if bar.income > 0 || (!daily && bar.expense === 0)}
            {@const height = flowBarHeight(bar.income, axis.span)}
            <rect class="positive" {x} y={axis.zeroY - height} width={FLOW_BAR} {height} />
          {/if}
          {#if bar.expense > 0}
            <rect class="negative" {x} y={axis.zeroY} width={FLOW_BAR} height={flowBarHeight(bar.expense, axis.span)} />
          {/if}
        {/each}
      </svg>
      <div class="labels" aria-hidden="true">
        {#each rows as row, index}<span>{index % step === 0 ? label(row.period) : ''}</span>{/each}
      </div>
      <input type="range" min="0" max={Math.max(1, rows.length - 1)} value={Math.max(0, active)}
        aria-label={'Lire les relevés · ' + heading} aria-valuetext={describe(rows[Math.max(0, active)])}
        onfocus={() => { selected = rows[Math.max(0, active)].period; }}
        oninput={event => { selected = rows[Math.min(event.currentTarget.valueAsNumber, rows.length - 1)].period; }}
        onblur={() => { selected = null; }} />
      {#if active >= 0}
        <output style:left={Math.max(0, Math.min(100, (active + .5) * FLOW_SLOT / axis.width * 100)) + '%'}
          style:transform={'translateX(-' + (active + .5) / rows.length * 100 + '%)'}>{describe(rows[active])}</output>
      {/if}
    </div>
  {:else}
    <p>Aucune variation de platine sur cette période.</p>
  {/if}
</section>

<style>
  section { min-width: 0; display: flex; flex-direction: column; gap: .5rem; border: 1px solid var(--border); border-radius: .6rem; padding: .75rem; background: var(--panel); color: var(--muted); }
  h2, dl, dl div { display: flex; align-items: baseline; flex-wrap: wrap; margin: 0; }
  h2 { justify-content: space-between; gap: .5rem; font-size: var(--type-small); line-height: 1.25; text-transform: uppercase; letter-spacing: .05em; }
  dl { gap: .25rem 1rem; justify-content: flex-end; font-size: var(--type-small); }
  dd { margin: 0 0 0 .35rem; }
  .profit { font: 700 1.5rem/1 var(--electron-display, system-ui); }
  .positive { color: var(--success); }
  .negative { color: var(--electron-danger); }
  .plot { position: relative; }
  svg { display: block; width: 100%; height: 8rem; }
  .daily svg { height: 6rem; }
  rect { fill: currentColor; opacity: .75; }
  .labels { display: flex; margin-top: .5rem; font-size: var(--type-caption); line-height: 1.45; }
  .labels span { flex: 1; min-width: 0; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; text-align: center; }
  input { position: absolute; width: 1px; height: 1px; opacity: 0; }
  .plot:focus-within { outline: 1px solid var(--accent); }
  output { position: absolute; top: .25rem; width: max-content; max-width: 100%; padding: .45rem; border: 1px solid var(--border); border-radius: .4rem; background: var(--panel); color: var(--text); pointer-events: none; font-size: var(--type-small); }
  p { text-align: center; padding: 1.5rem 0; font-size: max(12px, .88rem); margin: 0; }
</style>
