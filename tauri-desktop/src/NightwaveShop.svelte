<script>
  import { invoke } from '@tauri-apps/api/core';
  import { onMount } from 'svelte';
  import { worldDate } from './worldDisplay.js';
  import { filterOfferingGroups, verifiedOfferingSeason } from './nightwaveShop.js';

  let { season, now, onSources, onItem } = $props();
  let data = $state.raw(null);
  let busy = $state(false);
  let error = $state('');
  let category = $state(null);
  let query = $state('');
  let results = $state();

  const number = new Intl.NumberFormat('fr-FR');
  const verified = $derived(verifiedOfferingSeason(data, season, now));
  const groups = $derived(filterOfferingGroups(data?.groups ?? [], category, query));

  async function load() {
    if (busy) return;
    busy = true;
    try {
      data = await invoke('nightwave_offerings', { offline: false });
      if (category !== '' && !data.groups.some(group => group.name === category)) category = data.groups[0]?.name ?? '';
      error = '';
    } catch (problem) {
      error = String(problem);
      if (!data) {
        try {
          data = await invoke('nightwave_offerings', { offline: true });
          category = data.groups[0]?.name ?? '';
        }
        catch {}
      }
    } finally {
      busy = false;
    }
  }

  function selectCategory(next) {
    category = next;
    if (results) results.scrollTop = 0;
  }

  function recoverImage(event, item) {
    const image = event.currentTarget;
    if (item.fallbackImage && image.getAttribute('src') !== item.fallbackImage) image.src = item.fallbackImage;
    else image.hidden = true;
  }

  onMount(() => { void load(); });
</script>

<section aria-labelledby="nightwave-shop-title" class="nightwave-shop">
  <h2 id="nightwave-shop-title">Catalogue des Ondes nocturnes</h2>
  <p>Les offres en rotation sont des offres possibles. Vérifie la sélection de la semaine dans le jeu.</p>
  <button type="button" disabled={busy} onclick={load}>
    {data ? 'Actualiser le catalogue' : 'Charger le catalogue'}
  </button>
  {#if busy}<p role="status">Chargement du catalogue…</p>{/if}
  {#if error}<p role="status" class="notice">{data?.fallback ? 'Catalogue public indisponible · référence embarquée.' :
    (data ? 'Relevé précédent conservé · ' : '') + error}</p>{/if}
  {#if data && !verified}
    <p role="status">Le catalogue ne peut pas être confirmé pour la saison actuelle.</p>
  {:else if data}
    <p>{data.fallback ? data.seasonName + ' · Référence des offres permanentes' : 'Source WFHelper et wiki'}
      · {worldDate.format(data.generatedAt)}
      · <a href="https://wiki.warframe.com/w/Nightwave/Offerings" target="_blank" rel="noreferrer">Source du catalogue</a></p>
    <search class="filters" aria-label="Filtrer les offres possibles des Ondes nocturnes">
      <label>Rechercher un objet<input type="search" bind:value={query}></label>
    </search>
    <div class="nightwave-tabs" role="group" aria-label="Catégories des Ondes nocturnes">
      <button type="button" aria-pressed={!category} onclick={() => selectCategory('')}>Toutes</button>
      {#each data.groups as group (group.name)}
        <button type="button" aria-pressed={category === group.name} onclick={() => selectCategory(group.name)}>{group.name}</button>
      {/each}
    </div>
    <!-- svelte-ignore a11y_no_noninteractive_tabindex (Le catalogue défile aussi au clavier.) -->
    <div bind:this={results} class="offering-results" role="region" aria-label="Offres affichées" tabindex="0">
      {#each groups as group (group.name)}
        <div class="offering-group">
          {#if !category}<h3>{group.name}</h3>{/if}
          {#each group.sections as section}
            {#if section.name && (category || section.name !== group.name)}
              <svelte:element this={category ? 'h3' : 'h4'} class="offering-title">{section.name}</svelte:element>
            {/if}
            {#if section.creds != null}<p class="section-price">Tarif de la section · {number.format(section.creds)} crédits par objet</p>{/if}
            <ul class="nightwave-items">
              {#each section.items as item}
                <li>
                  {#if item.image || item.fallbackImage}
                    <img src={item.image ?? item.fallbackImage} width="52" height="52" alt="" loading="lazy"
                      onerror={(event) => recoverImage(event, item)}>
                  {/if}
                  {#if onItem}
                    <button type="button" class="nightwave-item" onclick={() => onItem({ ...item, name: item.label ?? item.name })}>
                      {item.label ?? item.name}{item.quantity > 1 ? ' ×' + number.format(item.quantity) : ''}
                    </button>
                  {:else}
                    <strong>{item.label ?? item.name}{item.quantity > 1 ? ' ×' + number.format(item.quantity) : ''}</strong>
                  {/if}
                  <span>{item.creds == null ? 'Prix inconnu' : number.format(item.creds) + ' crédits'}</span>
                  <small>{item.always == null ? 'Disponibilité inconnue' : item.always ? 'Permanente' : 'Rotation possible'}</small>
                  {#if item.owned != null}<small>{item.owned ? 'Possédé' : 'Non possédé'}</small>{/if}
                  {#if item.id && onSources}
                    <button type="button" aria-label={'Voir les sources de ' + (item.label ?? item.name)}
                      onclick={() => onSources({ id: item.id, name: item.name })}>Sources</button>
                  {/if}
                </li>
              {/each}
            </ul>
          {/each}
        </div>
      {:else}<p role="status">Aucune offre pour ces filtres.</p>{/each}
    </div>
  {/if}
</section>

<style>
  .nightwave-item { padding: .2rem .35rem; font-weight: 650; }
  .nightwave-shop { margin-block: 1.5rem; }
  .nightwave-shop .filters { margin-block: 1rem; }
  .offering-results { max-block-size: 24rem; overflow: auto; margin-block-start: .5rem; }
  .offering-group + .offering-group { border-block-start: 1px solid var(--border); padding-block-start: .5rem; }
  .offering-group h3, .offering-title { margin-block: .4rem; font-size: 1rem; }
  .section-price { color: var(--muted); margin-block: 0 .45rem; }
  .nightwave-tabs { display: flex; flex-wrap: wrap; gap: .35rem; }
  .nightwave-items { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 10rem), 1fr)); gap: .45rem; list-style: none; padding: 0; }
  .nightwave-items li { display: grid; justify-items: start; gap: .25rem; border: 1px solid var(--border); border-radius: .45rem; padding: .5rem; }
  .nightwave-items img { object-fit: contain; }
  .nightwave-items small { color: var(--muted); }
</style>
