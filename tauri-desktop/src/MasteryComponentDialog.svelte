<script>
  import { onMount } from 'svelte';
  import { dialogBackdrop } from './dialogBackdrop.js';
  import { invoke } from '@tauri-apps/api/core';

  let { part, parent, stateLabel, onSources, onClose } = $props();
  let dialog;
  let heading;
  let sources = $state.raw(null);
  let sourceError = $state(false);
  let price = $state.raw(null);
  let priceLoading = $state(true);
  let priceError = $state(false);
  const count = new Intl.NumberFormat('fr-FR', { maximumFractionDigits: 2 });

  onMount(() => {
    dialog.showModal();
    heading.focus({ preventScroll: true });
    let active = true;
    void invoke('wiki_search', { query: part.name, itemId: part.id, mode: 'item', exact: true, component: true, page: 0, reload: false })
      .then(result => { if (active) sources = result; })
      .catch(() => { if (active) sourceError = true; });
    void invoke('world_market_price', { gameRef: part.id, component: true })
      .then(result => { if (active) price = result; })
      .catch(() => { if (active) priceError = true; })
      .finally(() => { if (active) priceLoading = false; });
    return () => { active = false; };
  });

  async function openMarket() {
    try { await invoke('market_open_item', { slug: price.slug }); }
    catch { priceError = true; }
  }
</script>

<dialog use:dialogBackdrop bind:this={dialog} onclose={onClose} aria-labelledby="mastery-component-heading">
  <header>
    <div>
      <h2 id="mastery-component-heading" tabindex="-1" bind:this={heading}>{part.name}</h2>
      <p>{parent.name}{#if parent.mastered} · <span class="mastered">Maîtrisé</span>{/if}</p>
      {#if price?.blueprint}<p>Schéma échangeable</p>
      {:else if part.tradable || price}<p>Échangeable</p>{/if}
      <p data-part-quantity>{part.available == null ? 'Stock inconnu' : count.format(BigInt(part.available)) + ' en stock'} · {count.format(part.needed)} requis</p>
      <p>{stateLabel}</p>
    </div>
    <div class="actions">
      <button type="button" onclick={() => { dialog.close(); onSources(part); }}>Wiki</button>
      <button type="button" aria-label="Fermer la fiche" onclick={() => dialog.close()}>×</button>
    </div>
  </header>
  <section aria-label="Sources de butin">
    <h3>{sources?.blueprint_source ? 'Sources du schéma' : 'Sources de butin'}</h3>
    {#if sourceError}<p role="status">Sources indisponibles.</p>
    {:else if sources == null}<p role="status">Chargement des sources…</p>
    {:else if sources.rows.length}
      <ul>
        {#each sources.rows as source}
          <li><span>{source.place}</span><small>{[source.kind, source.mode, source.rarity].filter(Boolean).join(' · ')}</small>
            {#if source.chance != null}<strong>{count.format(source.chance)} %</strong>{/if}</li>
        {/each}
      </ul>
      {#if sources.total > sources.rows.length}
        <button type="button" onclick={() => { dialog.close(); onSources(part); }}>Voir toutes les sources</button>
      {/if}
    {:else}<p>Aucune source trouvée dans la table de butin.</p>{/if}
  </section>
  {#if priceLoading || priceError || price || part.tradable}
    <section aria-label="warframe.market">
      <h3>warframe.market{price?.blueprint ? ' · Prix du schéma' : ''}</h3>
      {#if priceLoading}<p role="status">Recherche d’une cotation…</p>
      {:else if priceError}<p role="status">Cotation indisponible.</p>
      {:else if price?.average != null}<p>{count.format(price.average)} platines · moyenne sur 48 h</p>
      {:else}<p>Aucune cotation disponible.</p>{/if}
      {#if price?.slug}<button type="button" onclick={openMarket}>Ouvrir sur warframe.market</button>{/if}
    </section>
  {/if}
</dialog>

<style>
  dialog { inline-size: min(41rem, calc(100% - 2rem)); max-block-size: calc(100dvh - 2rem); padding: 1.15rem; color: inherit; background: var(--panel); border: 1px solid var(--border); border-radius: .75rem; }
  dialog::backdrop { background: rgb(0 0 0 / .6); }
  header { gap: .75rem; align-items: flex-start; }
  h2 { font: 700 1.65rem var(--mastery-display); }
  h3 { margin: 0 0 .45rem; font: 700 1rem var(--mastery-display); }
  section { border-block-start: 1px solid var(--border); margin-block-start: .85rem; padding-block-start: .75rem; }
  .actions { display: flex; align-items: start; gap: .35rem; }
  .actions button { padding: .3rem .6rem; }
  .mastered { color: var(--success); }
  ul { display: grid; gap: .35rem; list-style: none; padding: 0; margin: 0 0 .5rem; }
  li { display: grid; grid-template-columns: minmax(0, 1fr) auto; gap: .05rem .75rem; padding: .35rem 0; border-block-end: 1px solid var(--border); }
  li span { overflow-wrap: anywhere; }
  li small { grid-row: 2; color: var(--muted); }
  li strong { grid-row: 1 / span 2; grid-column: 2; align-self: center; white-space: nowrap; }
</style>
