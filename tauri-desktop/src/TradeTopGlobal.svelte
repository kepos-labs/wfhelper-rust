<script>
  import { formatPlat } from '../../src/lib/stats/tradeAnalytics.ts';
  import { formatWfmAssetUrl, titleFromSlug } from '../../config/shared/wfm.ts';

  let { doc, busy, error, onOpen, canOpen } = $props();
  let mode = $state('volume');
  const days = $derived(doc?.windowDays || 7);
  const perDay = new Intl.NumberFormat('fr-FR', { maximumFractionDigits: 1 });
  const rows = $derived.by(() => {
    const items = doc?.items ?? [];
    if (!items.length || mode === 'volume') return items;
    // Preserve the published tie order only when the index covers every item.
    const bySlug = new Map(items.map(item => [item.slug, item]));
    const ordered = [...new Set(doc.byValue)].map(slug => bySlug.get(slug)).filter(Boolean);
    return ordered.length === items.length ? ordered : [...items].sort((a, b) => b.value - a.value);
  });
  const split = $derived(Math.ceil(rows.length / 2));
  const updated = $derived.by(() => {
    if (!doc?.generatedAt) return '';
    const minutes = Math.floor((Date.now() - doc.generatedAt) / 60000);
    if (minutes < 1) return 'Mis à jour à l’instant';
    return 'Mis à jour il y a ' + (minutes < 60 ? minutes + ' min' : Math.floor(minutes / 60) + ' h');
  });

  function thumbnail(thumb) {
    const url = formatWfmAssetUrl(thumb);
    return url?.startsWith('https://assets.wfhelper.com/wfm/') ? url : null;
  }
</script>

{#snippet column(items, offset)}
  <div class="column">
    <span></span><span></span>
    <span class="heading">Nom</span>
    <span class="heading number">Médiane</span>
    <span class="heading number">Volume</span>
    <span class="heading number">Valeur estimée</span>
    {#each items as row, index (row.slug)}
      {@const name = row.name || titleFromSlug(row.slug)}
      {@const src = thumbnail(row.thumb)}
      <span class="rank number">{offset + index + 1}</span>
      <span class="art" aria-hidden="true">
        {#if src}
          {#key src}
            <img {src} alt="" loading="lazy" referrerpolicy="no-referrer" onerror={event => event.currentTarget.hidden = true} />
          {/key}
        {/if}
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor">
          <rect x="4" y="4" width="16" height="16" rx="3" stroke-dasharray="3 2.5" />
          <path d="M9.6 9.9a2.4 2.4 0 1 1 3.3 2.2c-.6.25-.9.6-.9 1.2v.45" />
          <circle cx="12" cy="16.4" r="0.4" fill="currentColor" />
        </svg>
      </span>
      {#if canOpen(row)}
        <button type="button" class="name" title={name} aria-label={'Voir la fiche de ' + name} onclick={() => onOpen(row)}>{name}</button>
      {:else}
        <span class="name" title={name}>{name}</span>
      {/if}
      <span class="number">{formatPlat(row.median, 'fr-FR')}</span>
      <span class="number">{perDay.format(row.volume / days)}/jour</span>
      <strong class="number" data-analysis-top-traded-value>{formatPlat(row.value, 'fr-FR')}</strong>
    {/each}
  </div>
{/snippet}

<section data-analysis-top-traded aria-busy={busy}>
  <header>
    <h2>Objets les plus échangés sur warframe.market ({days} j)</h2>
    <div class="controls">
      {#if updated}<span data-analysis-top-traded-updated>{updated}</span>{/if}
      <button type="button" aria-pressed={mode === 'volume'} onclick={() => mode = 'volume'}>Volume</button>
      <button type="button" aria-pressed={mode === 'value'} onclick={() => mode = 'value'}>Valeur</button>
    </div>
  </header>
  {#if error}
    <p role="status">{typeof error === 'string' ? error : 'Classement indisponible.'}</p>
  {/if}
  {#if rows.length}
    <div class="scroll" data-analysis-top-traded-scroll>
      {@render column(rows.slice(0, split), 0)}
      {#if rows.length > split}{@render column(rows.slice(split), split)}{/if}
    </div>
  {:else if busy}
    <p>Chargement…</p>
  {:else if !error}
    <p data-analysis-top-traded-empty>Le classement apparaîtra après une semaine complète de ventes sur warframe.market.</p>
  {/if}
</section>

<style>
  section {
    --edge: light-dark(var(--border), rgb(212 168 67 / .1));
    --secondary: light-dark(var(--muted), #8d9ab3);
    display: flex;
    flex-direction: column;
    min-width: 0;
    padding: .75rem;
    gap: .5rem;
    background: var(--panel);
    border: 1px solid var(--edge);
    border-radius: .62rem;
    font-size: var(--type-small);
    line-height: 1rem;
  }
  header, .controls { display: flex; flex-wrap: wrap; align-items: baseline; gap: .5rem; color: var(--secondary); }
  header { justify-content: space-between; }
  h2, .heading { text-transform: uppercase; letter-spacing: .025em; }
  h2 { font: inherit; margin: 0; }
  h2, strong, button[aria-pressed=true] { font-weight: 600; }
  .controls { align-items: center; }
  .controls span, .heading, .rank { font-size: var(--type-caption); line-height: 1.5; }
  .controls button { height: 1.5rem; border-radius: .42rem; padding: 0 .5rem; background: var(--panel); color: var(--muted); border: 1px solid var(--edge); }
  .controls button:hover, .controls button[aria-pressed=true] { border-color: var(--accent); color: var(--accent); }
  .controls button[aria-pressed=true] { background: color-mix(in srgb, var(--accent) 18%, transparent); }
  .scroll {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    column-gap: 1.5rem;
    overflow-y: auto;
    max-height: 26rem;
    padding-right: .75rem;
    scrollbar-width: thin;
    scrollbar-color: var(--secondary) transparent;
  }
  @media (min-width: 1500px) {
    .scroll { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  }
  .column {
    display: grid;
    grid-template-columns: 1.75rem 2rem minmax(6rem, 1fr) auto auto auto;
    align-content: start;
    align-items: center;
    gap: .25rem .75rem;
    color: var(--secondary);
  }
  .number { text-align: right; white-space: nowrap; font-variant-numeric: tabular-nums; }
  span.number:not(.heading, .rank) { color: var(--muted); }
  .art { display: grid; place-items: center; height: 1.75rem; width: 1.75rem; border: 1px solid var(--edge); background: var(--control); border-radius: .25rem; overflow: hidden; }
  img, svg { width: 1.5rem; height: 1.5rem; object-fit: contain; }
  svg { opacity: .3; }
  img:not([hidden]) + svg { display: none; }
  .name, strong { color: light-dark(#232937, #e8e4dc); }
  .name { min-width: 0; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; font-size: max(12px, .875rem); line-height: 1.25rem; }
  button.name { text-align: left; background: transparent; padding: 0; border: none; border-radius: .42rem; }
  button.name:hover { background: var(--control); }
  p { color: var(--secondary); margin: 0; padding: 1rem 0; text-align: center; font-size: max(12px, .875rem); line-height: 1.25rem; }
</style>
