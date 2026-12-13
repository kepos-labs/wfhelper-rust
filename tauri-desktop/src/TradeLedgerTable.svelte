<script>
  import { tradeItemLabel } from '../../src/lib/stats/tradeAnalytics.ts';
  import WorldItemDialog from './WorldItemDialog.svelte';

  let { rows, local, disabled, query = $bindable(), type = $bindable(), page = $bindable(),
    onEdit, onSources, display, time } = $props();
  const date = new Intl.DateTimeFormat('fr-FR', { dateStyle: 'medium' });
  const limit = 50;
  const current = $derived(Math.min(page, Math.max(0, Math.ceil(rows.length / limit) - 1)));
  const offset = $derived(current * limit);
  const visible = $derived(rows.slice(offset, offset + limit));
  let detail = $state.raw(null);

  function itemText(item) {
    const label = tradeItemLabel({ displayName: item.name, internalName: item.internalName ?? '', wfmSlug: item.marketSlug });
    const suffix = label.secondary ?? (label.rank == null ? '' : 'Rang ' + label.rank);
    return (BigInt(item.quantity) > 1n ? display(item.quantity) + '× ' : '')
      + (label.primary || item.name || '?') + (suffix ? ' (' + suffix + ')' : '');
  }
</script>

<section data-analysis-table aria-label="Journal des transactions">
  <div class="filters">
    <h2>Journal des transactions</h2>
    <input type="search" aria-label="Rechercher dans le journal" placeholder={local ? 'Objet ou partenaire…' : 'Objet…'}
      spellcheck="false" autocomplete="off" bind:value={query} oninput={() => { page = 0; }} />
    <select aria-label="Type de transaction" bind:value={type} onchange={() => { page = 0; }}>
      <option value="">Tous</option>
      {#each ['Vente', 'Achat', 'Échange'] as value}<option {value}>{value}</option>{/each}
    </select>
    <span role="status" data-analysis-table-count>{rows.length ? offset + 1 : 0}–{offset + visible.length} sur {rows.length}</span>
    <button type="button" disabled={!current} onclick={() => { page = current - 1; }}>Préc.</button>
    <button type="button" disabled={offset + limit >= rows.length} onclick={() => { page = current + 1; }}>Suiv.</button>
  </div>
  {#if !visible.length}
    <p>Aucune transaction pour cette sélection.</p>
  {:else}
    <div class="scroll">
      <table>
        <thead><tr>
          <th>Date</th><th>Type</th><th>Objet</th>
          {#if local}<th>Partenaire</th>{/if}
          <th class="amount">Platine</th><th aria-label="Actions"></th>
        </tr></thead>
        <tbody>
          {#each visible as row, index (row.id ?? index)}
            <tr data-analysis-row={row.id}>
              <td title={time.format(new Date(row.date))}>{date.format(new Date(row.date))}</td>
              <td class:gain={row.kind === 'Vente'} class:loss={row.kind === 'Achat'}>{row.kind}</td>
              <td class="items">
                {#each row.items as item, i}
                  {#if i}, {/if}
                  {#if item.internalName?.startsWith('/Lotus/')}
                    <button class="item" type="button" title={item.direction} aria-haspopup="dialog"
                      onclick={() => { detail = { id: item.internalName, name: item.name }; }}>{itemText(item)}</button>
                  {:else}<span title={item.direction}>{itemText(item)}</span>{/if}
                {:else}—{/each}
              </td>
              {#if local}<td class="partner" title={row.partner ?? ''}>{row.partner || '—'}</td>{/if}
              <td class="amount">{display(row.platinum)}</td>
              <td class="actions">
                {#if row.source === 'gdpr'}<small>RGPD</small>{/if}
                {#if row.editedAt}<small class="edited">Modifié</small>{/if}
                {#if local}
                  <button type="button" {disabled} onclick={event => onEdit(row, event)}
                    aria-label={'Corriger l’échange du ' + time.format(new Date(row.date))}>Modifier</button>
                {:else}
                  <span>Crédits {display(row.credits)} · Taxe {display(row.tax)}</span>
                {/if}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
</section>
{#if detail}
  <WorldItemDialog item={detail} {onSources} onClose={() => { detail = null; }} />
{/if}

<style>
  section { min-width: 0; display: flex; flex-direction: column; gap: .5rem; min-height: 20rem; margin-block: .75rem; padding: .75rem; background: var(--panel); border: 1px solid var(--border); border-radius: .62rem; font-size: var(--type-small); line-height: 1rem; color: var(--muted); font-variant-numeric: tabular-nums; }
  h2, thead, small { text-transform: uppercase; letter-spacing: .025em; }
  h2 { font-size: inherit; margin: 0; }
  .filters { display: flex; gap: .5rem; flex-wrap: wrap; align-items: center; padding: 0; border: 0; }
  input, select, button { font: inherit; padding: .25rem .5rem; min-width: 0; }
  input { flex: 1; min-width: min(100%, 12rem); }
  select { width: auto; }
  .filters span { margin-left: auto; }
  .scroll { overflow: auto; max-height: 32rem; }
  table { width: 100%; border-collapse: collapse; }
  thead { font-size: var(--type-caption); line-height: .925rem; position: sticky; top: 0; background: var(--panel); }
  th, td { padding: .25rem .5rem; text-align: left; white-space: nowrap; }
  td { padding-block: .375rem; border-top: 1px solid var(--border); vertical-align: top; }
  tbody tr:hover { background: var(--control); }
  .items { white-space: normal; max-width: 24rem; overflow-wrap: anywhere; }
  .item { font: inherit; border: 0; padding: 0; background: transparent; color: inherit; text-align: left; }
  .item:hover { text-decoration: underline; }
  .partner { max-width: 10rem; overflow: hidden; text-overflow: ellipsis; }
  .amount, .actions { text-align: right; }
  td.amount, .items, select { color: light-dark(#232937, #e8e4dc); }
  .actions button, .filters button, select { background: var(--panel); }
  .actions button { padding: .2rem .5rem; }
  small { margin-right: .25rem; }
  .gain { color: var(--success); }
  .loss { color: var(--electron-danger); }
  .edited { color: var(--accent); }
  p { text-align: center; padding: 1.5rem 0; }
</style>
