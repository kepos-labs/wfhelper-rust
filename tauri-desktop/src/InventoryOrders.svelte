<script>
  import { marketWhisper, rankedOffers, unitPrice as price } from './marketOrders.js';

  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import RelicImage from './RelicImage.svelte';

  let { item, close, openMarket, openDetails, heading = $bindable() } = $props();
  let rank = $state(null);
  let live = $state(true);
  let book = $state.raw(null);
  let loading = $state(false);
  let error = $state('');
  let copied = $state('');
  let sorts = $state({ sell: 'best', buy: 'best' });
  const offers = side => rankedOffers(book, side, rank, live, sorts[side]);
  const amount = new Intl.NumberFormat('fr-FR', { maximumFractionDigits: 2 });
  const fmt = value => value == null ? '—' : amount.format(value) + 'p';
  const levels = $derived(Math.max(book?.item.max_rank ?? 0, item.rank ?? 0) + 1);

  const rows = $derived({ sell: offers('sell'), buy: offers('buy') });
  const sell = $derived(rows.sell.length ? Math.min(...rows.sell.map(price)) : null);
  const buy = $derived(rows.buy.length ? Math.max(...rows.buy.map(price)) : null);

  async function refresh() {
    if (loading) return;
    loading = true;
    try {
      book = await invoke('market_offers', { key: { by: 'gameRef', value: item.id }, rank: null, subtype: null, full: true });
      error = '';
    } catch (reason) {
      book = null;
      error = String(reason);
    } finally { loading = false; }
  }
  onMount(() => {
    rank = item.rank ?? null;
    refresh();
    const timer = setInterval(() => { if (!document.hidden) refresh(); }, 45000);
    return () => clearInterval(timer);
  });
  async function whisper(row, side) {
    try {
      await navigator.clipboard.writeText(marketWhisper(book.item.name, side, row));
      copied = 'Message copié pour ' + row.player;
    } catch { copied = 'Copie impossible.'; }
  }
</script>

<aside class="inventory-orderbook-panel" aria-label="Offres du marché">
  <div class="tools">
    <strong tabindex="-1" bind:this={heading}>Offres</strong>
    <button disabled={loading} onclick={refresh}>Actualiser</button>
    <button onclick={openDetails}>Détails</button>
    <button onclick={() => openMarket(rank)}>Marché</button>
    <button aria-label="Fermer les offres" onclick={close}>×</button>
  </div>
  <div class="item"><div class="thumb"><RelicImage image={item.image} fallback={item.fallback_image} size={50} /></div>
    <div><b>{item.name}</b><br />×{item.quantity}{#if item.rank != null} · Mod R{item.rank} · Vue R{rank}{/if}</div>
  </div>
  {#if error}<div role="alert">{error}</div>
  {:else if !book}<div role="status">Chargement…</div>
  {:else}
    <div class="metrics">
      <div>VENTE<b>{fmt(sell)}</b></div><div>ACHAT<b>{fmt(buy)}</b></div>
      <div>ÉCART<b>{fmt(sell != null && buy != null ? sell - buy : null)}</b></div>
    </div>
    <div class="order-controls">
      <label><input type="checkbox" bind:checked={live} /> En ligne ou en jeu uniquement</label>
      {#if item.rank != null}<label>RANG<select bind:value={rank} aria-label="Rang du mod">
        {#each Array(levels) as _, level}<option value={level}>R{level}</option>{/each}
      </select></label>{/if}
      <div class="pair">
        {#each ['sell','buy'] as side}
          <label>{side === 'sell' ? 'VENTES' : 'ACHATS'}
            <select bind:value={sorts[side]}>
              <option value="best">{side === 'sell' ? 'Meilleur prix' : 'Meilleure offre'}</option>
              <option value="reverse">{side === 'sell' ? 'Prix décroissant' : 'Prix croissant'}</option>
              <option value="quantity">Quantité décroissante</option><option value="name">Nom A–Z</option>
            </select>
          </label>
        {/each}
      </div>
    </div>
    {#if copied}<div role="status">{copied}</div>{/if}
    <div class="pair">
      {#each ['sell','buy'] as side}
        <section class:buy={side === 'buy'}>
          <h3>{side === 'sell' ? 'Ventes' : 'Achats'}</h3>
          {#each rows[side].slice(0,20) as row}
            <div class="listing">
              <b>{row.player ?? '—'}</b><strong>{fmt(price(row))}</strong>
              <span>{#if row.rank != null}R{row.rank} · {/if}×{row.quantity} · {row.status === 'ingame' ? 'En jeu' : row.status === 'online' ? 'En ligne' : 'Hors ligne'}</span>
              {#if row.per_trade > 1}<span>Lot de {row.per_trade} · {row.platinum}p</span>{/if}
              {#if row.player}<button onclick={() => whisper(row, side)}>Copier le message</button>{/if}
            </div>
          {:else}<div class="listing">Aucune offre</div>{/each}
        </section>
      {/each}
    </div>
  {/if}
</aside>

<style>
  aside { position: sticky; top: calc(var(--inventory-sticky-height, 0px) + .75rem); margin-block: 1rem; max-height: max(14rem, calc(100dvh - var(--inventory-sticky-height, 0px) - 4rem)); overflow-y: auto;
    display: grid; gap: 10px; padding: 10px; border-radius: 9px; background: #111827; color: #95a3ba;
    border: 1px solid #292e39; font: 500 var(--type-small)/1.35 var(--electron-display); overflow-wrap: anywhere; }
  @media(max-width:1100px) { aside { position: fixed; inset: .625rem .625rem .625rem auto; width: min(360px, calc(100vw - 5rem)); z-index: 40; align-content: start; } }
  .tools,.item { display:flex; align-items:center; gap:6px; }
  .thumb { width:52px; height:52px; background:#1b2334; border:1px solid #303747; border-radius:9px; display:grid; place-items:center; }
  .tools strong { margin-right:auto; font-size:15px; }
  b,strong { color:#e7e4dc; }
  button,select { font:inherit; min-height:24px; padding:4px 7px; color:#d5dbea; background:#1b2334; border:1px solid #303747; border-radius:6px; }
  button:hover { border-color:#d4a843; }
  select { display:block; width:100%; margin-top:3px; }
  .metrics,.pair { display:grid; grid-template-columns:repeat(2,minmax(0,1fr)); gap:6px; }
  .metrics { grid-template-columns:repeat(3,1fr); }
  .metrics div,.order-controls,section { background:#131b2b; border:1px solid #292e39; border-radius:8px; padding:7px; }
  .metrics b { display:block; }
  .order-controls { display:grid; gap:6px; }
  .order-controls label { min-width: 0; display: block; }
  .order-controls input { width: auto; accent-color:#d4a843; vertical-align:middle; }
  section { padding:0; align-self:start; overflow:hidden; }
  h3 { margin:0; text-align:center; font-size:var(--type-small); background:#193333; padding:6px; }
  h3,.metrics div:first-child b { color:#42da91; }
  .buy h3 { background:#342531; }
  .buy h3,.metrics div:nth-child(2) b { color:#ff7279; }
  .listing { display:grid; gap:5px; padding:7px; border-top:1px dashed #303747; }
  .listing strong { color:#e9b847; grid-column:2; grid-row:1; }
  .listing span,.listing button { grid-column:1/-1; }
</style>
