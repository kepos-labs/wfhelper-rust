<script>
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';

  let { id, refinement } = $props();
  const date = new Intl.DateTimeFormat('fr-FR', { dateStyle: 'medium' });
  const amount = new Intl.NumberFormat('fr-FR', { maximumFractionDigits: 2 });
  let description = $state('');
  let history = $state('Recherche dans l’historique…');
  let market = $state.raw(null);
  let status = $state('Recherche de prix…');

  onMount(() => {
    let active = true;
    void invoke('relic_description', { id }).then(text => {
      if (active) description = text ?? '';
    }).catch(() => { if (active) description = 'Description indisponible.'; });
    void invoke('baro_catalog', { reload: false }).then(result => {
      if (!active) return;
      const last = result?.history?.rows?.find(row => row.id === id)?.lastSeen;
      history = Number.isFinite(last) ? 'Dernière apparition le ' + date.format(last)
        : result?.history ? 'Aucune apparition enregistrée' : 'Historique indisponible';
    }).catch(() => { if (active) history = 'Historique indisponible'; });
    void invoke('world_market_price', { gameRef: id }).then(result => {
      if (!active) return;
      market = result;
      status = result?.average == null ? 'Aucune cotation récente.'
        : amount.format(result.average) + ' platines · moyenne des ventes sur 48 h';
    }).catch(() => { if (active) status = 'Cotation indisponible.'; });
    return () => { active = false; };
  });

  async function openMarket() {
    try { await invoke('market_open_item', { slug: market.slug }); }
    catch { status = 'Impossible d’ouvrir warframe.market.'; }
  }
</script>

<div class="summary">
  <p>{#if refinement}{refinement} · {/if}Baro · {history}</p>
  {#if description}<p>{description}</p>{/if}
</div>
<h2>Warframe.market</h2>
<p role="status">{status}</p>
{#if market?.slug}<button type="button" onclick={openMarket}>Ouvrir sur warframe.market</button>{/if}

<style>
  @media (min-width: 650px) {
    .summary { margin-inline-start: 120px; min-block-size: 4.5rem; }
  }
  p { color: var(--muted); font-size: var(--type-small); margin: .35rem 0; overflow-wrap: anywhere; }
  h2 { font: 700 1rem var(--electron-display); margin-block: 1rem .5rem; }
  button { font-size: var(--type-small); color: var(--accent); }
</style>
