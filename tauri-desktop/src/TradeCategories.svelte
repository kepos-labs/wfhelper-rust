<script>
  import { invoke } from '@tauri-apps/api/core';
  import WorldItemDialog from './WorldItemDialog.svelte';
  import { tradeLinks } from './tradeLinks.js';
  import {
    TRADE_ITEM_KINDS, UNCATEGORIZED, categoryNames, clearCategoryOverride, distinctItemCategories,
    formatPlat, itemKey, loadCategoryOverrides, saveCategoryOverrides, tradeItemKind, tradeItemLabel, typeRollup, withCategoryOverrides, worthToday,
  } from '../../src/lib/stats/tradeAnalytics.ts';
  import { STAT_RESOURCES } from '../../config/shared/statsTypes.ts';

  let { rows, onSources } = $props();
  let detail = $state.raw(null);
  let references = $state.raw({});
  let art = $state.raw({});
  const labels = new Map([
    ['riven', 'Rivens'], ['prime', 'Prime'], ['set', 'Ensembles'], ['mod', 'Mods'],
    ['arcane', 'Arcanes'], ['relic', 'Reliques'], ['resource', 'Ressources'], ['other', 'Autres'],
    [UNCATEGORIZED, 'Sans catégorie'],
  ]);
  const colors = new Map([
    ['riven', 'var(--accent)'], ['prime', '#ffbc21'], ['set', '#60a5fa'], ['mod', 'var(--success)'],
    ['arcane', 'var(--electron-danger)'], ['relic', '#ab8434'], ['resource', 'var(--text)'], ['other', 'var(--muted)'],
  ]);
  const palette = ['riven', 'set', 'mod', 'prime', 'arcane', 'relic'];
  const resourceIds = new Set(STAT_RESOURCES.filter(r => r.source.kind === 'misc').map(r => r.source.uniqueName));
  const label = kind => labels.get(kind) ?? kind;
  const pct = new Intl.NumberFormat('fr-FR', { maximumFractionDigits: 1 });
  let overrides = $state.raw(loadCategoryOverrides());
  let dialog;
  let search = $state('');
  let storageIssue = $state(false);

  // Adapt local ledger rows without passing partner names or altering the ledger.
  const events = $derived(rows.map(row => ({
    type: row.kind === 'Vente' ? 'sale' : row.kind === 'Achat' ? 'purchase' : 'trade',
    platChange: Number(row.platinum),
    incomplete: row.itemsIncomplete,
    items: row.items.map(item => ({
      displayName: item.name, internalName: item.internalName ?? '', wfmSlug: item.marketSlug,
      count: Number(item.quantity), direction: item.direction === 'Donné' ? 'given' : item.direction === 'Reçu' ? 'received' : null,
    })),
  })));
  const priced = $derived(events.filter(event => !event.incomplete && Number.isSafeInteger(event.platChange)
    && event.items.every(item => item.direction && Number.isSafeInteger(item.count) && item.count > 0)));
  const resolve = $derived(withCategoryOverrides(item => tradeItemKind(item,
    value => resourceIds.has(value.internalName) ? 'resource' : ''), overrides));
  const items = $derived(distinctItemCategories(events, resolve, overrides));
  const sold = $derived(priced.flatMap(event => event.type === 'sale'
    ? event.items.filter(item => item.direction === 'given') : []));
  const soldIds = $derived([...new Set(sold.flatMap(item => [
    ...(item.internalName.startsWith('/Lotus/') ? [item.internalName] : []),
    ...(item.wfmSlug && /^[a-z0-9_]+$/.test(item.wfmSlug) ? [item.wfmSlug] : []),
  ]))]);
  const links = $derived(tradeLinks(sold, references, itemKey));
  let quotes = $state.raw({});
  let warning = $state('');
  $effect(() => {
    const ids = soldIds;
    let active = true;
    let timer;
    quotes = {};
    references = {};
    art = {};
    warning = '';
    async function read() {
      try {
        const prices = {};
        const refs = {};
        const images = {};
        let expiry = Infinity;
        for (let i = 0; i < ids.length; i += 1000) {
          const started = performance.now();
          const batch = ids.slice(i, i + 1000);
          const report = await invoke('inventory_market_values', {
            itemIds: batch.filter(key => key.startsWith('/Lotus/')),
            itemSlugs: batch.filter(key => !key.startsWith('/Lotus/')), refresh: false, includeStock: false,
          });
          if (!active) return;
          Object.assign(refs, report?.references);
          Object.assign(images, report?.art);
          for (const [id, value] of Object.entries(report?.items ?? {})) {
            const until = started + value.ttl_ms;
            if (Number.isFinite(value.platinum) && until > performance.now()) {
              prices[id] = value.platinum;
              expiry = Math.min(expiry, until);
            }
          }
        }
        if (active) {
          quotes = prices;
          references = refs;
          art = images;
          warning = '';
          timer = setTimeout(() => { quotes = {}; void read(); }, Math.max(100, Math.min(30000, expiry - performance.now())));
        }
      } catch {
        if (active) {
          quotes = {};
          warning = 'Cotations locales indisponibles.';
          timer = setTimeout(read, 30000);
        }
      }
    }
    if (ids.length) void read();
    return () => { active = false; clearTimeout(timer); };
  });
  const worth = $derived(worthToday(priced, item => tradeItemLabel(item).rank == null
    ? quotes[links.get(itemKey(item))] ?? null : null));
  const visible = $derived(items.filter(item => item.name.toLowerCase().includes(search.trim().toLowerCase())).slice(0, 300));
  const suggestions = $derived([...new Set([...TRADE_ITEM_KINDS, ...categoryNames(items)].map(label))]);
  const table = $derived.by(() => {
    let spare = 0;
    return typeRollup(priced, resolve).map(row => ({
      ...row, color: colors.get(row.kind) ?? colors.get(palette[spare++ % palette.length]),
    }));
  });
  const slices = $derived.by(() => {
    const total = table.reduce((sum, row) => sum + row.revenue, 0);
    let used = 0;
    return table.filter(row => row.revenue > 0).map(row => {
      const share = 100 * row.revenue / total;
      const offset = 25 - used;
      used += share;
      return { ...row, share, offset };
    });
  });

  function save(next) {
    overrides = next;
    saveCategoryOverrides(next);
    const stored = loadCategoryOverrides();
    storageIssue = Object.keys(stored).length !== Object.keys(next).length ||
      Object.entries(next).some(([key, value]) => stored[key] !== value);
  }

  function edit(key, raw) {
    const name = raw.trim();
    const builtin = TRADE_ITEM_KINDS.find(kind => label(kind).toLowerCase() === name.toLowerCase());
    save(name ? { ...overrides, [key]: builtin ?? name } : clearCategoryOverride(overrides, key));
  }
</script>

<section aria-label="Ventilation des transactions" data-analysis-types>
  <header>
    <h2>Par type d’objet</h2>
    <button type="button" onclick={() => { search = ''; dialog.showModal(); }}>Modifier les catégories</button>
  </header>
  {#if priced.length !== events.length}<p>Les échanges incomplets ou hors limites sont exclus de cette ventilation.</p>{/if}
  {#if !table.length}
    <p>Aucun objet vendu ou acheté à répartir.</p>
  {:else}
    <div class="breakdown">
      {#if slices.length}
        <div class="donut">
          <h3>Part des recettes</h3>
          <svg viewBox="0 0 42 42" aria-hidden="true">
            {#each slices as slice (slice.kind)}
              <circle cx="21" cy="21" r="15.915494" fill="none" stroke={slice.color} stroke-width="6"
                stroke-dasharray={slice.share + ' ' + (100 - slice.share)} stroke-dashoffset={slice.offset} opacity=".85">
                <title>{label(slice.kind)} {pct.format(slice.share)} %</title>
              </circle>
            {/each}
          </svg>
          {#each slices as slice (slice.kind)}
            <div class="legend"><i style:background={slice.color}></i><span>{label(slice.kind)}</span>{pct.format(slice.share)} %</div>
          {/each}
        </div>
      {/if}
      <div class="table-wrap">
        <table>
          <thead><tr><th>Type</th><th>Recettes</th><th>Dépenses</th><th>Bénéfice</th><th>Marge</th><th>Vendus</th><th>Achetés</th></tr></thead>
          <tbody>
            {#each table as row (row.kind)}
              <tr data-analysis-type={row.kind}>
                <th scope="row" title={label(row.kind)}><i style:background={row.color}></i>{label(row.kind)}</th>
                <td class="gain">{formatPlat(row.revenue, 'fr-FR')}</td>
                <td class="loss">{formatPlat(row.expenses, 'fr-FR')}</td>
                <td class={row.profit >= 0 ? 'gain' : 'loss'}>{formatPlat(row.profit, 'fr-FR')}</td>
                <td>{row.marginPct == null ? '—' : pct.format(row.marginPct) + ' %'}</td>
                <td>{row.soldUnits}</td><td>{row.boughtUnits}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    </div>
  {/if}
</section>

<section data-analysis-worth aria-label="Valeur actuelle des ventes">
  <header><h2>Valeur actuelle des ventes</h2><span>Cotations en cache · hors objets classés</span></header>
  <div class="worth-summary">
    <span>Maintenant <b>{worth.pricedUnits ? formatPlat(worth.totalWorth, 'fr-FR') : '—'}</b></span>
    <span>Encaissé <strong>{formatPlat(worth.realized, 'fr-FR')}</strong></span>
    {#if worth.pricedUnits && !worth.unpricedUnits}
      {@const difference = worth.totalWorth - worth.realized}
      <strong class={difference >= 0 ? 'gain' : 'loss'}>Écart {difference > 0 ? '+' : ''}{formatPlat(difference, 'fr-FR')} p</strong>
    {/if}
  </div>
  {#if warning}<span role="status">{warning}</span>{/if}
  {#if worth.unpricedUnits}<span>{worth.unpricedUnits} unité(s) sans cotation · estimation partielle</span>{/if}
  <div class="worth-rows">
    {#each worth.rows as row (row.key)}
      {@const id = links.get(row.key)}
      {#snippet content()}
        <span>{row.name} {row.secondary ?? ''} {row.rank == null ? '' : '· Rang ' + row.rank}</span>
        <span>×{row.units}</span><strong>{row.worth == null ? '—' : formatPlat(row.worth, 'fr-FR') + ' p'}</strong>
      {/snippet}
      {#if id}
        <button type="button" aria-haspopup="dialog" aria-label={'Détail de ' + row.name}
          onclick={() => { detail = { id, name: row.name, image: art[id]?.image, fallbackImage: art[id]?.fallback_image }; }}>
          {@render content()}
        </button>
      {:else}<div>{@render content()}</div>{/if}
    {:else}<p>Aucun objet vendu sur cette période.</p>{/each}
  </div>
</section>

{#if detail}
  <WorldItemDialog item={detail} {onSources} onClose={() => { detail = null; }} />
{/if}

<dialog bind:this={dialog} aria-label="Modifier les catégories" onclick={event => {
  if (event.target === dialog) dialog.close();
}}>
  <div class="editor" data-analysis-category-editor>
    <header>
      <div><h2>Modifier les catégories</h2>Choisis un type ou saisis une catégorie personnalisée.</div>
      <button type="button" onclick={() => save({})}>Tout réinitialiser</button>
      <button type="button" onclick={() => dialog.close()}>Fermer</button>
    </header>
    {#if storageIssue}<p role="alert">Impossible d’enregistrer les catégories sur cet appareil.</p>{/if}
    <input type="search" aria-label="Rechercher un objet" placeholder="Rechercher…" bind:value={search} />
    <datalist id="analysis-category-options">
      {#each suggestions as category}<option value={category}></option>{/each}
    </datalist>
    <div class="entries">
      {#each visible as item (item.key)}
        <div class="entry">
          <span title={item.name}>{item.name} {item.secondary ?? ''} {item.rank == null ? '' : '· Rang ' + item.rank}</span>
          <input list="analysis-category-options" aria-label={'Catégorie de ' + item.name}
            value={item.resolved === UNCATEGORIZED ? '' : label(item.resolved)}
            placeholder="Sans catégorie" onchange={event => edit(item.key, event.currentTarget.value)} />
          <button type="button" disabled={!item.overridden} onclick={() => edit(item.key, '')}>Réinitialiser</button>
        </div>
      {:else}<p>Aucun objet trouvé.</p>{/each}
    </div>
  </div>
</dialog>

<style>
  section, dialog { min-width: 0; color: var(--muted); background: var(--panel); border: 1px solid var(--border); border-radius: .65rem; font-size: .75rem; }
  section, .editor { display: flex; flex-direction: column; gap: .75rem; padding: .75rem; }
  header, .breakdown { display: flex; flex-wrap: wrap; align-items: center; gap: .5rem; }
  header > :first-child { margin-right: auto; }
  h2, h3 { font-size: .75rem; text-transform: uppercase; letter-spacing: .05em; margin: 0; }
  h3 { font-size: .65rem; }
  button, input { font: inherit; padding: .18rem .5rem; min-width: 0; }
  thead { text-transform: uppercase; font-size: .64rem; }
  .breakdown { gap: 1rem; align-items: start; }
  .worth-summary { display: flex; flex-wrap: wrap; align-items: baseline; gap: .25rem 1.25rem; }
  .worth-summary b { font: 700 1.5rem/1 var(--electron-display, system-ui); color: var(--text); }
  .worth-summary strong { font-size: 1rem; }
  .worth-rows { max-height: 16rem; overflow: auto; }
  .worth-rows > :is(div, button) { display: grid; grid-template-columns: minmax(0, 1fr) auto auto; gap: .5rem; padding: .2rem; overflow-wrap: anywhere; }
  .worth-rows button { width: 100%; text-align: start; border: 0; background: transparent; color: inherit; }
  .worth-rows button:hover { background: var(--control); }
  .donut { width: 10rem; }
  svg { display: block; width: 7rem; margin: .5rem auto; }
  i { display: inline-block; border-radius: 50%; width: .5rem; height: .5rem; margin-right: .4rem; flex: none; }
  .legend { display: flex; align-items: center; font-size: .7rem; }
  .legend span, .entry span, th { overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .legend span { margin-right: auto; }
  .table-wrap { flex: 1; min-width: min(100%, 16rem); overflow-x: auto; }
  table { width: 100%; border-collapse: collapse; font-variant-numeric: tabular-nums; }
  th, td { padding: .25rem .24rem; text-align: end; white-space: nowrap; max-width: 9rem; }
  th:first-child { text-align: start; }
  tbody tr { border-top: 1px solid var(--border); }
  .gain { color: var(--success); }
  .loss { color: var(--electron-danger); }
  dialog { width: min(48rem, 92vw); padding: 0; }
  dialog::backdrop { background: rgb(0 0 0 / .6); }
  .editor { padding: 1rem; max-height: 80vh; }
  .entries { overflow-y: auto; }
  .entry { display: grid; grid-template-columns: minmax(0, 1fr) min(12rem, 39%) auto; gap: .5rem; align-items: center; padding: .35rem .2rem; }
  .entry span { font-size: .875rem; color: var(--text); }
  .editor input[type=search] { padding-block: .6rem; }
</style>
