<script>
  import { invoke } from '@tauri-apps/api/core';
  import { worldDate } from './worldDisplay.js';

  let data = $state.raw(null);
  let busy = $state(false);
  let error = $state('');
  let category = $state('');
  let query = $state('');

  const number = new Intl.NumberFormat('fr-FR');
  const groups = $derived((data?.groups ?? [])
    .filter(group => !category || group.name === category)
    .map(group => ({ ...group, items: group.items.filter(item =>
      item.name.toLowerCase().includes(query.trim().toLowerCase())) }))
    .filter(group => group.items.length));

  async function load() {
    if (busy) return;
    busy = true;
    try {
      data = await invoke('nightwave_offerings');
      if (!data.groups.some(group => group.name === category)) category = '';
      error = '';
    } catch (problem) {
      error = String(problem);
    } finally {
      busy = false;
    }
  }
</script>

<section aria-labelledby="nightwave-shop-title" class="nightwave-shop">
  <h2 id="nightwave-shop-title">Catalogue des Ondes nocturnes</h2>
  <p>Les offres en rotation sont des offres possibles. Vérifie la sélection de la semaine dans le jeu.</p>
  <button type="button" disabled={busy} onclick={load}>
    {data ? 'Actualiser le catalogue' : 'Charger le catalogue'}
  </button>
  {#if busy}<p role="status">Chargement du catalogue…</p>{/if}
  {#if error}<p role="status" class="notice">{data ? 'Relevé précédent conservé · ' : ''}{error}</p>{/if}
  {#if data}
    <p>Source WFHelper et wiki · {worldDate.format(data.generatedAt)}</p>
    <search class="filters" aria-label="Filtrer les offres possibles des Ondes nocturnes">
      <label>Rechercher un objet<input type="search" bind:value={query}></label>
      <label>Catégorie<select bind:value={category}>
        <option value="">Toutes</option>
        {#each data.groups as group}<option value={group.name}>{group.name}</option>{/each}
      </select></label>
    </search>
    {#each groups as group (group.name)}
      <details>
        <summary>{group.name} · {number.format(group.items.length)}</summary>
        <table class="nightwave-table">
          <thead><tr><th scope="col">Objet</th><th scope="col">Crédits des Ondes nocturnes</th>
            <th scope="col">Disponibilité</th></tr></thead>
          <tbody>
            {#each group.items as item}
              <tr><th scope="row">{item.name}{item.quantity > 1 ? ' ×' + number.format(item.quantity) : ''}
                <small>{item.category}</small></th>
                <td>{item.creds == null ? 'Inconnu' : number.format(item.creds)}</td>
                <td>{item.always == null ? 'Inconnue' : item.always ? 'Permanente' : 'En rotation'}</td></tr>
            {/each}
          </tbody>
        </table>
      </details>
    {:else}<p role="status">Aucune offre pour ces filtres.</p>{/each}
  {/if}
</section>

<style>
  .nightwave-shop { margin-block: 1.5rem; }
  .nightwave-shop .filters { margin-block: 1rem; }
  .nightwave-shop details { padding-block: .65rem; border-block-end: 1px solid var(--border); }
  summary { cursor: pointer; }
  .nightwave-table { inline-size: 100%; margin-block-start: .45rem; }
  .nightwave-table tbody th { font-weight: normal; }
  .nightwave-table small { display: block; color: var(--muted); }
</style>