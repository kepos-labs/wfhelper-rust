<script module>
  const count = new Intl.NumberFormat('fr-FR');
  const metric = new Intl.NumberFormat('fr-FR', { maximumFractionDigits: 2 });
</script>

<script>
  import InventoryShards from './InventoryShards.svelte';
  import { saleAtRank, quoteLabel } from './inventoryDisplay.js';
  import RelicImage from './RelicImage.svelte';
  import platinumIcon from '../../assets/Platinum.png?no-inline';
  import ducatIcon from '../../assets/icons/misc/ducats.png?no-inline';

  let {
    received, now, row, category, group, platinum, ducats, rankCap, estimate, showSetProgress, badges,
    active = false, selectionMode = false, selected = false, selectable = true,
    onOpen, onExpand, onToggle, safe = null,
  } = $props();
  const available = $derived(!selectionMode || selectable);
  const incomplete = $derived(showSetProgress && row.missingTypes > 0);
  const ranked = $derived(rankCap > 0 && row.rank != null);
  const mastered = $derived(ranked && row.rank === rankCap);
  const showDucats = $derived(group === 'all' || group === 'parts' || group === 'sets');
  const ratio = $derived(ducats > 0 && platinum > 0 ? ducats / platinum : null);

  function activate(event) {
    if (selectionMode || event.ctrlKey || event.shiftKey || event.metaKey) {
      if (selectable) onToggle(row, event);
    } else {
      onOpen(row, event.currentTarget);
    }
  }
</script>

<div class="card-shell">
  <button type="button" class="item-card" class:mastered class:prime={estimate?.prime_part || row.group === 'sets' || /\bPrime\b/i.test(row.originalName ?? row.name)}
    data-inventory-card={row.id} aria-pressed={selectionMode ? selected : active}
    disabled={!available} onclick={activate}>
    <span class="item-img-wrap">
      <RelicImage image={row.image} fallback={row.fallback_image} size={96} />
      <span class="marks">{@render badges(row)}</span>
      {#if selectionMode}
        <span class="check" aria-hidden="true" data-inventory-select-item={row.id}>{selected ? '✓' : ''}</span>
      {/if}
      <b class:incomplete>
        {#if incomplete}
          {row.parts.length - row.missingTypes}/{row.parts.length}
        {:else}
          ×{count.format(row.quantity)}
          {#if safe != null && safe < row.quantity}
            <span class="safe" data-safe-to-sell={safe} title="Quantité disponible après réservations">({count.format(safe)})</span>
          {/if}
        {/if}
      </b>
    </span>
    <span class="item-body">
      <span class="item-name" title={row.name}>{row.name}</span>
      <span class="item-type">{row.group === 'mods' ? 'Mod' : row.group === 'arcanes' ? 'Arcane' : category}
        {#if incomplete}
          · {count.format(row.missingTypes)} {row.missingTypes === 1 ? 'pièce' : 'pièces'} à compléter
        {:else if row.group === 'sets'}
          · {count.format(row.quantity)} {row.quantity === 1n ? 'ensemble complet' : 'ensembles complets'}
        {/if}
      </span>
      {#if row.shardCopies?.length}<InventoryShards copies={row.shardCopies} />{/if}
      <span class="metrics">
        <span class:known={platinum != null} title={quoteLabel(row, estimate, platinum)}><img src={platinumIcon} alt="Platines" />{platinum == null ? '-' : metric.format(platinum)}</span>
        {#if showDucats}
          <span class:known={ducats != null}><img src={ducatIcon} alt="Ducats" />{ducats == null ? '-' : count.format(ducats)}</span>
          <span class:known={ratio != null} title="Ducats par platine"><img src={ducatIcon} alt="Ducats" />/<img src={platinumIcon} alt="Platine" />{ratio == null ? '-' : metric.format(ratio)}</span>
        {/if}
      </span>
      {#if rankCap > 0 && estimate?.ranks}
        <span class="rank-orders" title="Ventes conclues sur 48 h · moyenne pondérée par volume">
          {#each [rankCap, 0] as rank}
            {@const sale = saleAtRank(estimate, rank, received, now)}
            <span class="inventory-rank-order-box"><span>Rang {rank}</span><strong>{sale == null ? '—' : metric.format(sale) + ' PL'}</strong></span>
          {/each}
        </span>
      {/if}
      {#if ranked}
        <span class="item-rank-bar" aria-hidden="true"><span class:max={mastered} style:width={Math.min(100, 100 * row.rank / rankCap) + '%'}></span></span>
        <span class="item-rank-text" aria-label={'Rang ' + row.rank + ' sur ' + rankCap}>{row.rank}/{rankCap}</span>
      {:else if row.rank !== undefined}
        <span class="item-rank-text">{row.rank === null ? 'Rang inconnu' : 'Rang ' + row.rank}</span>
      {:else if rankCap > 0}
        <span class="item-rank-text" title="Rang individuel indisponible">Rang max. {rankCap}</span>
      {/if}
    </span>
  </button>
  {#if !selectionMode}
    <button class="card-detail" type="button" aria-label={'Détails de ' + row.name}
      onclick={event => (onExpand ?? onOpen)(row, event.currentTarget)}>Détails</button>
  {/if}
</div>

<style>
  .card-shell { min-width: 0; position: relative; display: grid; }
  .item-card {
    display: flex; flex-direction: column; min-width: 0; width: 100%; padding: 0;
    overflow: hidden; contain: layout paint style; text-align: start;
    border: 1px solid var(--border); border-radius: .62rem; background: var(--panel);
    transition: border-color .12s, background-color .12s;
  }
  .item-card.mastered { border-color: color-mix(in srgb, var(--success) 25%, transparent); }
  .item-card.prime { border-color: color-mix(in srgb, var(--accent) 30%, transparent); }
  .card-shell:is(:hover, :focus-within) .item-card:enabled { background: var(--control); border-color: var(--muted); }
  .item-card[aria-pressed=true] { outline: 2px solid var(--accent); outline-offset: -2px; color: inherit; background: var(--panel); }
  .item-card:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
  .item-img-wrap {
    position: relative; display: grid; place-items: center; height: 120px;
    padding: .6rem; border-bottom: 1px solid var(--border);
    background: color-mix(in oklab, var(--panel) 65%, black);
  }
  .item-img-wrap:not(:has(img))::before {
    content: '?'; color: var(--muted); opacity: .46; border: 2px dashed currentColor;
    border-radius: .6rem; width: 2rem; text-align: center; font: 600 1.25rem/2rem var(--electron-display);
  }
  .marks { position: absolute; inset: .4rem auto auto .4rem; display: flex; gap: .2rem; }
  .item-img-wrap b {
    position: absolute; right: .5rem; bottom: .375rem;
    font: 700 1rem/1.5 var(--electron-display); color: var(--success);
    text-shadow: 0 1px 2px rgb(0 0 0 / .8);
  }
  .safe { color: var(--warning); }
  .item-img-wrap .incomplete { color: var(--electron-blue); }
  .card-detail, .check {
    position: absolute; top: .375rem; right: .375rem; padding: .125rem .375rem;
    border: 1px solid var(--border); border-radius: .25rem;
    background: var(--sidebar); color: var(--muted); font: 600 var(--type-small)/1.33 var(--electron-display);
  }
  .card-detail { opacity: 0; transition: opacity .1s; }
  .card-shell:is(:hover, :focus-within) .card-detail { opacity: 1; }
  .card-detail:hover { border-color: var(--accent); color: var(--accent); }
  .check { display: grid; place-items: center; padding: 0; width: 1.15rem; height: 1.15rem; }
  [aria-pressed=true] .check { color: light-dark(white, #0a0e17); background: var(--accent); }
  .item-body { display: flex; flex-direction: column; gap: .2rem; padding: .62rem .68rem; min-width: 0; }
  .item-name { overflow: hidden; white-space: nowrap; text-overflow: ellipsis; font: 600 max(13px, .9rem)/1.5 var(--electron-display); }
  .item-type { font-size: var(--type-small); color: var(--muted); }
  .metrics {
    display: flex; flex-wrap: wrap; align-items: center; gap: .25rem .75rem;
    min-height: 1.75rem; margin-top: .25rem; font: 700 1rem/1.5 var(--electron-display);
    letter-spacing: .02em; color: var(--muted); overflow-wrap: anywhere;
  }
  .metrics span { display: inline-flex; align-items: center; gap: .25rem; }
  .metrics img { width: 1rem; height: 1rem; object-fit: contain; }
  .metrics .known { color: var(--accent); }
  .rank-orders { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: .25rem; }
  .inventory-rank-order-box {
    display: grid; gap: .125rem; min-height: 2rem; align-content: center;
    border: 1px solid color-mix(in oklab, var(--accent) 50%, transparent);
    background: color-mix(in oklab, var(--accent) 20%, transparent);
    border-radius: .375rem; padding: .25rem .375rem;
    font: 400 var(--type-small)/1.33 var(--electron-display); letter-spacing: .04em;
    color: var(--accent);
  }
  .inventory-rank-order-box strong { font: 700 var(--type-small)/1.05 var(--electron-display); letter-spacing: .01em; }
  .item-rank-text { font-size: var(--type-caption); color: var(--muted); }
  .item-rank-bar { margin-top: .2rem; height: .28rem; width: 100%; overflow: hidden; border-radius: 999px; background: var(--border); }
  .item-rank-bar span { display: block; height: 100%; background: var(--warning); border-radius: inherit; }
  .item-rank-bar .max { background: var(--success); }
</style>
