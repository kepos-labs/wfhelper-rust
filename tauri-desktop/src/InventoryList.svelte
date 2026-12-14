<script>
  import InventoryShards from './InventoryShards.svelte';
  import { INVENTORY_LIST_COLUMNS } from '../../src/components/inventory/inventoryListColumns.ts';
  import RelicImage from './RelicImage.svelte';
  import { estimateFor, quote, quoteLabel } from './inventoryDisplay.js';

  let {
    rows, selected, showSetProgress, sort, displayCategory, valuation, valuationClock,
    badges, marks, group, onMarket, selectionMode, onOpen, onSort, isChecked, onToggle,
    isSelectable = () => true,
  } = $props();

  const number = new Intl.NumberFormat('fr-FR', { maximumFractionDigits: 2 });
  const labels = {
    icon: 'Image', name: 'Nom', owned: 'Possédé', mastery: 'Maîtrise',
    platinum: 'Platines', ducats: 'Ducats', order: 'Marché',
  };
  const sorts = {
    name: ['name', 'name-desc'],
    owned: ['quantity', 'quantity-asc'],
    platinum: ['platinum', 'platinum-asc'],
    ducats: ['ducats', 'ducats-asc'],
  };
  const showDucats = $derived(['all', 'parts', 'sets'].includes(group));
  const columns = $derived(INVENTORY_LIST_COLUMNS.filter(c => showDucats || c.key !== 'ducats'));

  function activate(row, event) {
    if (selectionMode || event.ctrlKey || event.shiftKey || event.metaKey) {
      if (isSelectable(row)) onToggle(row, event);
    } else {
      onOpen(row, event.currentTarget.closest('tr').querySelector('.row-name'));
    }
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex (keyboard scrolling of the inventory) -->
<div class="inventory-table list" role="region" aria-label="Objets et quantités en stock" tabindex="0">
  <table aria-label="Objets et quantités en stock">
    <thead>
      <tr>
        {#if selectionMode}<th scope="col"><span class="sr-only">Sélection</span></th>{/if}
        {#each columns as column (column.key)}
          {@const key = column.key}
          {@const choices = key === 'owned' && showSetProgress ? ['missing-parts'] : sorts[key]}
          {@const active = choices?.includes(sort)}
          {@const direction = sort === 'name' || sort.endsWith('-asc') ? 'ascending' : sort === 'missing-parts' ? 'other' : 'descending'}
          <th scope="col" data-list-column={key} class:numeric={column.numeric}
            aria-sort={active ? direction : choices ? 'none' : undefined}>
            {#if key === 'icon'}
              <span class="sr-only">{labels[key]}</span>
            {:else if choices}
              <button type="button" class:active data-list-sort={column.sortKey}
                onclick={() => onSort(sort === choices[0] && choices[1] ? choices[1] : choices[0])}>
                {labels[key]}<span aria-hidden="true">{active ? (direction === 'ascending' ? '↑' : '↓') : '↕'}</span>
              </button>
            {:else}{labels[key]}{/if}
          </th>
        {/each}
      </tr>
    </thead>
    <tbody>
      {#each rows as row (row.key)}
        {@const checked = selectionMode && isChecked(row)}
        {@const disabled = selectionMode && !isSelectable(row)}
        {@const estimate = estimateFor(row, valuation.items)}
        {@const price = quote(row, valuation, valuationClock, 'platinum')}
        {@const ducats = showDucats ? quote(row, valuation, valuationClock, 'ducats') : null}
        {@const mastered = marks[row.group === 'sets' ? 'set:' + row.id : row.id]?.includes('M')}
        {@const incomplete = showSetProgress && row.missingTypes > 0}
        <!-- svelte-ignore a11y_click_events_have_key_events a11y_no_noninteractive_element_interactions (the name button also opens the row with the keyboard) -->
        <tr data-list-row={row.id} class:selected={checked || (!selectionMode && selected === row.key)}
          class:disabled onclick={event => activate(row, event)}>
          {#if selectionMode}
            <td class="check">
              <input type="checkbox" {checked} {disabled} aria-label={'Sélectionner ' + row.name}
                onclick={event => { event.stopPropagation(); onToggle(row, event); }} />
            </td>
          {/if}
          <td class="art"><span><RelicImage image={row.image} fallback={row.fallback_image} size={28} /></span></td>
          <th scope="row">
            <button type="button" class="row-name" {disabled} aria-pressed={selectionMode ? checked : selected === row.key}
              class:prime={estimate?.prime_part || row.group === 'sets' || /\bPrime\b/i.test(row.originalName ?? row.name)}
              onclick={event => { event.stopPropagation(); activate(row, event); }}>{row.name}</button>
            <span class="category">{displayCategory(row)} {@render badges(row)}</span>
            {#if row.shardCopies?.length}<InventoryShards copies={row.shardCopies} />{/if}
          </th>
          <td class="numeric stock" data-owned>
            {#if incomplete}
              <span title={number.format(row.missingTypes) + ' pièces à compléter'}>{row.parts.length - row.missingTypes}/{row.parts.length}</span>
            {:else}{number.format(row.quantity)}{/if}
          </td>
          <td class="rank" class:known={row.rank != null ? row.rank === row.maxRank : mastered}>
            {#if row.rank != null}
              {row.rank}{row.maxRank != null ? '/' + row.maxRank : ''}
            {:else if row.rank === null}Rang inconnu
            {:else if mastered}Maîtrisé
            {:else}—{/if}
          </td>
          <td class="numeric" class:price={price != null} title={quoteLabel(row, estimate, price)}>{price == null ? '—' : number.format(price)}</td>
          {#if showDucats}
            <td class="numeric" class:price={ducats != null}>{ducats == null ? '—' : number.format(ducats)}</td>
          {/if}
          <td>
            {#if !row.build && row.group !== 'resources' && !selectionMode && (!row.parts || estimate?.slug)}
              <button class="market" type="button" title="Consulter les offres du marché"
                aria-label={'Offres du marché · ' + row.name}
                onclick={event => { event.stopPropagation(); onMarket(row.parts ? { ...row, slug: estimate.slug } : row); }}>
                <svg aria-hidden="true" width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5">
                  <path d="M7 3H2v11h11V9M7 9l7-7m-5 0h5v5" />
                </svg>
              </button>
            {:else}—{/if}
          </td>
        </tr>
      {/each}
    </tbody>
  </table>
</div>

<style>
  .inventory-table.list { max-height: max(18rem, 61dvh); border: none; border-radius: 0; margin-top: .75rem; }
  .list table { border-collapse: separate; border-spacing: 0; font-size: max(.875rem, 13px); }
  .list thead { z-index: 1; background: var(--sidebar); }
  .list :is(th,td) { padding: .25rem .5rem; border-bottom: 1px solid var(--border); text-align: left; }
  .list thead th { padding-block: .5rem; font-size: var(--type-small); white-space: nowrap; letter-spacing: .04em; font-weight: 600; text-transform: uppercase; }
  .list thead th:last-child, .list tbody td:last-child { width: 1%; text-align: center; }
  .list :is(td,thead th), .category { color: var(--muted); }
  .list :is(td,th).numeric { text-align: right; font-variant-numeric: tabular-nums; }
  .list tbody tr { cursor: pointer; }
  .list tbody tr:nth-child(odd) { background: transparent; }
  .list tbody tr:hover { background: var(--control); }
  .list tbody tr.selected { background: var(--nav-selected); }
  .list tbody tr.disabled { opacity: .5; cursor: default; }
  .list :is(td,th) button { display: inline-flex; gap: .35rem; padding: 0; background: transparent; color: inherit; border: 0; align-items: center; font: inherit; letter-spacing: inherit; text-transform: inherit; }
  .list :is(td,th) button:is(:hover,.active,.prime), .list td.price { color: var(--accent); }
  .list tbody th { min-width: 10rem; overflow-wrap: anywhere; font-weight: 600; }
  .category { display: flex; flex-wrap: wrap; align-items: center; gap: .36rem; font-size: var(--type-caption); font-weight: 400; }
  .art, .check { width: 1px; }
  .check input { accent-color: var(--accent); }
  .art span { display: grid; width: 32px; height: 32px; place-items: center; background: var(--panel); border: 1px solid var(--border); border-radius: .25rem; overflow: hidden; }
  .list td.stock { font-weight: 600; }
  .list td.stock, .list td.known { color: var(--success); }
  .rank { font-size: var(--type-small); white-space: nowrap; font-variant-numeric: tabular-nums; }
  .list td .market { padding: .3rem; }
</style>
