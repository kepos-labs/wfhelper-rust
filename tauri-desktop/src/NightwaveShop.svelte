<script>
  import { invoke } from '@tauri-apps/api/core';
  import { onMount } from 'svelte';
  import { worldDate } from './worldDisplay.js';

  let { season, now, onSources } = $props();
  let data = $state.raw(null);
  let busy = $state(false);
  let error = $state('');
  let category = $state(null);
  let query = $state('');

  const number = new Intl.NumberFormat('fr-FR');
  const normalize = value => String(value ?? '').replace(/\s+/gu, '').toLowerCase();
  const verified = $derived(!data?.fallback || (season?.start <= now && now < season.end &&
    normalize(season.affiliation) === normalize(data.seasonAffiliation)));
  const groups = $derived((data?.groups ?? [])
    .filter(group => !category || group.name === category)
    .map(group => ({ ...group, items: group.items.filter(item =>
      (item.name + ' ' + (item.label ?? '')).toLowerCase().includes(query.trim().toLowerCase())) }))
    .filter(group => group.items.length));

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
    <p>La référence embarquée ne peut pas être confirmée pour la saison actuelle.</p>
  {:else if data}
    <p>{data.fallback ? data.seasonName + ' · Référence des offres permanentes' : 'Source WFHelper et wiki'}
      · {worldDate.format(data.generatedAt)}
      · <a href="https://wiki.warframe.com/w/Nightwave/Offerings" target="_blank" rel="noreferrer">Source du catalogue</a></p>
    <search class="filters" aria-label="Filtrer les offres possibles des Ondes nocturnes">
      <label>Rechercher un objet<input type="search" bind:value={query}></label>
    </search>
    <div class="nightwave-tabs" role="group" aria-label="Catégories des Ondes nocturnes">
      <button type="button" aria-pressed={!category} onclick={() => { category = ''; }}>Toutes</button>
      {#each data.groups as group (group.name)}
        <button type="button" aria-pressed={category === group.name} onclick={() => { category = group.name; }}>{group.name}</button>
      {/each}
    </div>
    {#each groups as group (group.name)}
      <details>
        <summary>{group.name} · {number.format(group.items.length)}</summary>
        <ul class="nightwave-items">
            {#each group.items as item}
              <li>
                {#if item.image || item.fallbackImage}
                  <img src={item.image ?? item.fallbackImage} width="52" height="52" alt="" loading="lazy"
                    onerror={(event) => recoverImage(event, item)}>
                {/if}
                <strong>{item.label ?? item.name}{item.quantity > 1 ? ' ×' + number.format(item.quantity) : ''}</strong>
                <span>{item.creds == null ? 'Prix inconnu' : number.format(item.creds) + ' crédits'}</span>
                <small>{item.category} · {item.always == null ? 'Disponibilité inconnue' : item.always ? 'Permanente' : 'Rotation possible'}</small>
                {#if item.owned != null}<small>{item.owned ? 'Possédé' : 'Non possédé'}</small>{/if}
                {#if item.id && onSources}
                  <button type="button" aria-label={'Voir les sources de ' + (item.label ?? item.name)}
                    onclick={() => onSources({ id: item.id, name: item.name })}>Sources</button>
                {/if}
              </li>
            {/each}
        </ul>
      </details>
    {:else}<p role="status">Aucune offre pour ces filtres.</p>{/each}
  {/if}
</section>

<style>
  .nightwave-shop { margin-block: 1.5rem; }
  .nightwave-shop .filters { margin-block: 1rem; }
  .nightwave-shop details { padding-block: .65rem; border-block-end: 1px solid var(--border); }
  summary { cursor: pointer; }
  .nightwave-tabs { display: flex; flex-wrap: wrap; gap: .35rem; }
  .nightwave-items { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 10rem), 1fr)); gap: .45rem; list-style: none; padding: 0; }
  .nightwave-items li { display: grid; justify-items: start; gap: .25rem; border: 1px solid var(--border); border-radius: .45rem; padding: .5rem; }
  .nightwave-items img { object-fit: contain; }
  .nightwave-items small { color: var(--muted); }
</style>
