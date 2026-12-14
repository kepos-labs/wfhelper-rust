<script>
  import { remaining, worldDate } from './worldDisplay.js';
  import AdversaryVendors from './AdversaryVendors.svelte';

  let { vendors, rotations, now, onEquipment, onSources, onItem, panel = 'all' } = $props();
  const number = new Intl.NumberFormat('fr-FR');
  let lookup = $state('');
  const deals = $derived((vendors?.darvo ?? []).filter(deal => deal.end > now));
  const varzia = $derived(vendors?.varzia);
  const varziaActive = $derived(varzia && varzia.start <= now && varzia.end > now);
  const offers = $derived((varzia?.offerings ?? []).filter(row =>
    row.name.toLowerCase().includes(lookup.trim().toLowerCase())));
  const steel = $derived(vendors?.teshin);
  const steelActive = $derived(steel?.current && steel.end > now);

  function recoverImage(event, deal) {
    const image = event.currentTarget;
    if (deal.fallbackImage && image.getAttribute('src') !== deal.fallbackImage) image.src = deal.fallbackImage;
    else image.hidden = true;
  }
</script>

{#if panel === 'all' || panel === 'darvo'}
<section class="vendor" aria-label="Offre de Darvo">
  {#if panel === 'all'}
  <h2 id="darvo-rotations">Offre de Darvo</h2>
  {/if}
  {#each deals as deal}
    <article class="darvo-deal">
      {#if deal.image || deal.fallbackImage}
        <img src={deal.image ?? deal.fallbackImage} width="64" height="64" alt="" loading="lazy"
          onerror={(event) => recoverImage(event, deal)}>
      {/if}
      <div>
        <h3>{#if onItem}<button type="button" class="darvo-item" onclick={() => onItem(deal)}>{deal.name}</button>{:else}{deal.name}{/if}</h3>
        <p><strong>{deal.salePrice == null ? 'Prix inconnu' : number.format(deal.salePrice) + ' platinum'}</strong>
          {#if deal.originalPrice != null} · <s>{number.format(deal.originalPrice)} platinum</s>{/if}
          {#if deal.discount != null} · −{number.format(deal.discount)} %{/if}</p>
        <p>{deal.remainingStock == null ? 'Stock inconnu' : deal.remainingStock === 0 ? 'Épuisé' : number.format(deal.remainingStock) + ' en stock'}
          {#if deal.sold != null && deal.total != null} · {number.format(deal.sold)} vendus sur {number.format(deal.total)}{/if}
          · Fin dans {remaining(deal.end, now)}</p>
        {#if deal.id && (onSources || (deal.masterable && onEquipment))}
          <div class="darvo-actions">
            {#if deal.masterable && onEquipment}
              <button type="button" aria-label={'Voir la fiche de ' + deal.name} onclick={() => onEquipment(deal)}>Fiche de maîtrise</button>
            {/if}
            {#if onSources}
              <button type="button" aria-label={'Voir les sources de ' + deal.name} onclick={() => onSources(deal)}>Sources dans le Wiki</button>
            {/if}
          </div>
        {/if}
      </div>
    </article>
  {:else}
    <p>Aucune offre active dans ce relevé.</p>
  {/each}
</section>
{/if}

{#if panel === 'all'}
<section class="vendor" aria-labelledby="varzia-rotations">
  <h2 id="varzia-rotations">Varzia · Résurgence Prime</h2>
  {#if varzia}
    <p>{varzia.location ?? 'Bazar de Maroo'} · {varzia.start > now ? 'Début dans ' + remaining(varzia.start, now)
      : varziaActive ? 'Fin dans ' + remaining(varzia.end, now) : 'Rotation terminée'}</p>
    {#if varziaActive}
      <search aria-label="Filtrer les offres de Varzia" class="filters">
        <label>Rechercher un objet<input type="search" bind:value={lookup}></label>
      </search>
      {#if offers.length}
        <table>
          <thead><tr><th scope="col">Objet</th><th scope="col">Coût</th></tr></thead>
          <tbody>{#each offers as offer}
            <tr><th scope="row">{offer.name}</th>
              <td>{[offer.aya == null ? '' : number.format(offer.aya) + ' Aya',
                offer.regalAya == null ? '' : number.format(offer.regalAya) + ' Aya raffiné'].filter(Boolean).join(' · ') || 'Inconnu'}</td></tr>
          {/each}</tbody>
        </table>
      {:else}<p role="status">Aucune offre pour cette recherche dans le relevé.</p>{/if}
    {/if}
    {#if varzia.announced.length}
      <details>
        <summary>Rotations suivantes publiées</summary>
        <ul>{#each varzia.announced as entry}
          {#if entry.end > now}<li>{entry.name} · Jusqu’au {worldDate.format(entry.end)}</li>{/if}
        {/each}</ul>
      </details>
    {/if}
  {:else}<p>Rotation indisponible dans ce relevé.</p>{/if}
</section>
{/if}

{#if panel === 'all' || panel === 'teshin'}
<section class="vendor" aria-label="Teshin · Route de l’Acier">
  {#if panel === 'all'}
  <h2 id="teshin-rotations">Teshin · Route de l’Acier</h2>
  {/if}
  {#if steelActive}
    <article><h3>{steel.current.name}</h3>
      <p>{steel.current.cost == null ? 'Coût inconnu' : number.format(steel.current.cost) + ' essences d’acier'} · {remaining(steel.end, now)}</p>
    </article>
    {#if panel === 'teshin' && steel.next?.length}
      <ul class="teshin-next">
        {#each steel.next.slice(0, 2) as entry}
          <li><span>Dans {remaining(steel.end + (entry.week - 1) * 604_800_000, now)} · <strong>{entry.name}</strong></span>
            {#if entry.cost != null}<span>{number.format(entry.cost)} essences d’acier</span>{/if}
          </li>
        {/each}
      </ul>
    {:else if steel.next?.length}
      <details>
        <summary>Ordre des prochaines offres</summary>
        <ol>{#each steel.next as entry}
          <li>{entry.name}{entry.cost == null ? '' : ' · ' + number.format(entry.cost) + ' essences d’acier'}</li>
        {/each}</ol>
      </details>
    {/if}
  {:else}<p>Offre hebdomadaire indisponible dans ce relevé.</p>{/if}
  {#if panel === 'all' && steel?.permanent?.length}
    <details>
      <summary>Offres permanentes</summary>
      <ul>{#each steel.permanent as entry}
        <li>{entry.name}{entry.cost == null ? '' : ' · ' + number.format(entry.cost) + ' essences d’acier'}</li>
      {/each}</ul>
    </details>
  {/if}
</section>
{/if}

{#if panel === 'all' || panel === 'rotations'}
  <AdversaryVendors {rotations} {now} {onEquipment} {onItem} />
{/if}

<style>
  .darvo-item { padding: .18rem .35rem; }
  .teshin-next { padding: 0; list-style: none; }
  .teshin-next li { display: flex; flex-wrap: wrap; justify-content: space-between; gap: .25rem .75rem; padding-block: .25rem; }
  .vendor { margin-block: 1.25rem; }
  .vendor article { margin-block: .6rem; padding: .6rem .8rem; border: 1px solid var(--border); border-radius: .55rem; background: var(--panel); }
  .vendor article h3 { margin: 0; font-size: 1.1rem; }
  .darvo-deal, .darvo-actions { display: flex; flex-wrap: wrap; gap: .6rem; }
  .darvo-deal img { object-fit: contain; }
  .darvo-deal p { margin-block: .35rem; }
  .vendor table { display: table; inline-size: 100%; margin-block: .7rem; }
  .vendor tbody th { font-weight: normal; }
  .vendor details { margin-block-start: .55rem; }
  .vendor summary { cursor: pointer; }
</style>
