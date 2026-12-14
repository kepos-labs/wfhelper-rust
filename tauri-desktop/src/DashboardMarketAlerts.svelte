<script>
  import { onMount } from 'svelte';
  import { MARKET_FAVORITES_KEY, favoriteKey, marketAlertRows, marketFavoriteLabel, marketFavorites } from './marketFavorites.js';

  let { limit, observed, now, openMarket, children } = $props();
  const statusLabels = {
    hit: 'Seuil atteint', miss: 'Seuil non atteint', stale: 'Dernier relevé expiré',
    unchecked: 'Seuil non vérifié', 'no-offer': 'Aucune offre de ce côté',
  };
  const time = new Intl.DateTimeFormat('fr-FR', { timeStyle: 'short' });
  const amount = new Intl.NumberFormat('fr-FR', { maximumFractionDigits: 2 });
  let favorites = $state.raw([]);
  let warning = $state('');
  const alerts = $derived(marketAlertRows(favorites, observed, now));
  const recentHits = $derived(alerts.filter(row => row.status === 'hit').length);

  function readRules() {
    try {
      favorites = marketFavorites(JSON.parse(localStorage.getItem(MARKET_FAVORITES_KEY) ?? '[]'));
      warning = '';
    } catch { warning = 'Les alertes enregistrées ne peuvent pas être lues.'; }
  }

  onMount(() => {
    readRules();
    function sync(event) {
      if (event.key === null || event.key === MARKET_FAVORITES_KEY) readRules();
    }
    window.addEventListener('storage', sync);
    return () => window.removeEventListener('storage', sync);
  });
</script>

<article class="market-alert-widget">
  {#if warning}<p class="notice" role="status">{warning}</p>{/if}
  {#if alerts.length}
    <p>{amount.format(recentHits)} seuil(s) atteint(s) · {amount.format(alerts.length)} alerte(s)</p>
    <p>Les seuils sont vérifiés lors de la consultation d’une offre dans le Marché.</p>
    <ul>
      {#each alerts.slice(0, limit) as { item, status, date, order } (favoriteKey(item))}
        <li>
          {#if openMarket}
            <button type="button" onclick={() => openMarket(item)}>{marketFavoriteLabel(item)}</button>
          {:else}<strong>{marketFavoriteLabel(item)}</strong>{/if}
          <span>{item.alert.side === 'buy' ? 'Achat' : 'Vente'} · {amount.format(Number(item.alert.price))} platines par unité</span>
          <span>{statusLabels[status]}{order ? ' · ' + amount.format(order.platinum) + ' platines / ' + amount.format(order.per_trade) : ''}
            {date != null ? ' · ' + time.format(date) : ''}</span>
        </li>
      {/each}
    </ul>
  {:else if !warning}
    <small>Surveillance du marché · 0 alerte active</small>
    {@render children()}
  {/if}
</article>

<style>
  .market-alert-widget small { display: block; color: var(--muted); text-transform: uppercase; margin-bottom: 1rem; }
  .market-alert-widget ul { margin: .55rem 0 0; padding: 0; list-style: none; }
  .market-alert-widget li { display: grid; gap: .25rem; justify-items: start; padding: .5rem 0; border-top: 1px solid var(--border); }
  .market-alert-widget li span { font-size: max(12px, .88rem); color: var(--muted); }
  .market-alert-widget button { text-align: start; overflow-wrap: anywhere; }
</style>
