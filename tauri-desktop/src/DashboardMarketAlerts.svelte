<script>
  import { onMount } from 'svelte';
  import { MARKET_FAVORITES_KEY, favoriteKey, marketAlertRows, marketFavoriteLabel, marketFavorites } from './marketFavorites.js';

  let { observed, now, openMarket } = $props();
  const limitKey = 'wfhelper-dashboard-market-alert-limit';
  const limits = [3, 5, 10, 20];
  const statusLabels = {
    hit: 'Seuil atteint', miss: 'Seuil non atteint', stale: 'Dernier relevé expiré',
    unchecked: 'Seuil non vérifié', 'no-offer': 'Aucune offre de ce côté',
  };
  const time = new Intl.DateTimeFormat('fr-FR', { timeStyle: 'short' });
  const amount = new Intl.NumberFormat('fr-FR', { maximumFractionDigits: 2 });
  let favorites = $state.raw([]);
  let limit = $state(5);
  let warning = $state('');
  const alerts = $derived(marketAlertRows(favorites, observed, now));
  const recentHits = $derived(alerts.filter(row => row.status === 'hit').length);

  function readRules() {
    try {
      favorites = marketFavorites(JSON.parse(localStorage.getItem(MARKET_FAVORITES_KEY) ?? '[]'));
      warning = '';
    } catch { warning = 'Les alertes enregistrées ne peuvent pas être lues.'; }
  }

  function chooseLimit(event) {
    limit = Number(event.currentTarget.value);
    try { localStorage.setItem(limitKey, String(limit)); } catch {}
  }

  onMount(() => {
    readRules();
    try {
      const saved = Number(localStorage.getItem(limitKey));
      if (limits.includes(saved)) limit = saved;
    } catch {}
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
    <label for="dashboard-market-alert-limit">Nombre de lignes</label>
    <select id="dashboard-market-alert-limit" value={limit} onchange={chooseLimit}>
      {#each limits as option}<option value={option}>{option}</option>{/each}
    </select>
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
    <p>Aucune alerte configurée dans les favoris du Marché.</p>
  {/if}
</article>

<style>
  .market-alert-widget ul { margin: .55rem 0 0; padding: 0; list-style: none; }
  .market-alert-widget li { display: grid; gap: .25rem; justify-items: start; padding: .5rem 0; border-top: 1px solid var(--border); }
  .market-alert-widget li span { font-size: .88rem; color: var(--muted); }
  .market-alert-widget button { text-align: start; overflow-wrap: anywhere; }
  .market-alert-widget select { margin-inline-start: .45rem; }
</style>
