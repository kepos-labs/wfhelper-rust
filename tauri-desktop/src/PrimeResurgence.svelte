<script>
  import { remaining, worldDate } from './worldDisplay.js';
  import RelicImage from './RelicImage.svelte';

  let { rotation, now, onEquipment, onSources, onItem, compact = false } = $props();
  const active = $derived(rotation?.start <= now && now < rotation.end);
  const announced = $derived((rotation?.announced ?? []).filter(entry => entry.end > now));
  const number = new Intl.NumberFormat('fr-FR');

  function cost(offer) {
    return [offer.aya == null ? '' : number.format(offer.aya) + ' Aya',
      offer.regalAya == null ? '' : number.format(offer.regalAya) + ' Aya raffiné'].filter(Boolean).join(' · ');
  }

  function recoverImage(event, item) {
    const image = event.currentTarget;
    if (item.fallbackImage && image.getAttribute('src') !== item.fallbackImage) image.src = item.fallbackImage;
    else image.hidden = true;
  }
</script>

<section aria-label="Résurgence Prime">
  {#if !compact}<h2>Résurgence Prime</h2>{/if}
  {#if active}
    <p>{compact ? '' : (rotation.location ?? 'Bazar de Maroo') + ' · '}Fin de la rotation dans {remaining(rotation.end, now)}</p>
    <div class="resurgence-grid">
      {#each rotation.featured ?? [] as item (item.id)}
        {#if onItem}
          <button type="button" class="resurgence-item" onclick={() => onItem(item)}>
            <RelicImage image={item.image} fallback={item.fallbackImage} size={80} />
            <strong>{item.name}</strong>
            {#if item.owned != null}<span>{item.owned ? 'Possédé' : 'Non possédé'}</span>{/if}
          </button>
        {:else}
        <details>
          <summary>
            {#if item.image || item.fallbackImage}
              <img src={item.image ?? item.fallbackImage} alt="" width="80" height="80" loading="lazy"
                onerror={(event) => recoverImage(event, item)}>
            {/if}
            <strong>{item.name}</strong>
            {#if item.owned != null}<span>{item.owned ? 'Possédé' : 'Non possédé'}</span>{/if}
          </summary>
          {#if item.bundleOnly}
            <p>Inclus dans {item.bundleName}.</p>
          {:else if cost(item)}
            <p>{cost(item)}</p>
          {:else}
            <p>Coût indisponible.</p>
          {/if}
          <div class="equipment-actions">
            {#if item.masterable && onEquipment}
              <button type="button" aria-label={'Voir la fiche de ' + item.name}
                onclick={() => onEquipment(item)}>Fiche de maîtrise</button>
            {/if}
            {#if onSources}
              <button type="button" aria-label={'Voir les sources de ' + item.name}
                onclick={() => onSources(item)}>Sources dans le Wiki</button>
            {/if}
          </div>
        </details>
        {/if}
      {:else}
        <p>Aucun équipement Prime identifié dans cette rotation.</p>
      {/each}
    </div>
    {#if !compact && rotation.packs?.length}
      <h3>Packs de la rotation</h3>
      <ul class="pack-list">
        {#each rotation.packs as pack (pack.id)}
          <li>
            <details>
              <summary>{pack.name}{cost(pack) ? ' · ' + cost(pack) : ''}</summary>
              {#if pack.image}
                <img src={pack.image} alt="" width="90" height="90" loading="lazy"
                  onerror={(event) => recoverImage(event, pack)}>
              {/if}
              {#if pack.equipment?.length}
                <ul>
                  {#each pack.equipment as item}
                    <li>
                      <strong>{item.name}</strong>{item.quantity > 1 ? ' × ' + number.format(item.quantity) : ''}
                      {#if item.owned != null} · {item.owned ? 'Possédé' : 'Non possédé'}{/if}
                      {#if item.masterable && onEquipment}
                        <button type="button" aria-label={'Voir la fiche de ' + item.name}
                          onclick={() => onEquipment(item)}>Fiche de maîtrise</button>
                      {/if}
                      {#if onSources}
                        <button type="button" aria-label={'Voir les sources de ' + item.name}
                          onclick={() => onSources(item)}>Sources dans le Wiki</button>
                      {/if}
                    </li>
                  {/each}
                </ul>
              {:else if pack.equipment}
                <p>Aucun équipement Prime recensé pour ce pack.</p>
              {:else}
                <p>Contenu indisponible dans le catalogue public.</p>
              {/if}
            </details>
          </li>
        {/each}
      </ul>
    {/if}
  {:else if rotation?.start > now}
    <p>Début dans {remaining(rotation.start, now)}.</p>
  {:else if rotation}
    <p>Rotation terminée · actualise le relevé pour connaître la suivante.</p>
  {:else}
    <p>Rotation indisponible dans ce relevé.</p>
  {/if}
  {#if !compact && announced.length}
    <details class="announced">
      <summary>Rotations suivantes publiées</summary>
      <ul>{#each announced as entry}
        <li>{entry.name} · Jusqu’au {worldDate.format(entry.end)}</li>
      {/each}</ul>
    </details>
  {/if}
</section>

<style>
  h2 { margin: 0; }
  .resurgence-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 8.5rem), 1fr)); gap: .55rem; }
  .resurgence-item { display: grid; align-content: start; justify-items: center; gap: .25rem; background: var(--panel); overflow-wrap: anywhere; }
  .resurgence-item span { color: var(--muted); font-size: .8rem; }
  .resurgence-grid details { min-inline-size: 0; padding: .6rem; border: 1px solid var(--border); border-radius: .55rem; background: var(--panel); }
  .resurgence-grid summary { display: grid; gap: .35rem; justify-items: center; text-align: center; cursor: pointer; }
  .resurgence-grid img { object-fit: contain; }
  .resurgence-grid p { margin-block-end: 0; }
  .equipment-actions { display: grid; gap: .35rem; margin-block-start: .45rem; }
  .resurgence-grid span { font-size: .82rem; }
  .announced { margin-block-start: .65rem; }
  .announced summary { cursor: pointer; }
  .pack-list { display: grid; gap: .45rem; padding-inline-start: 0; list-style: none; }
  .pack-list > li { padding: .55rem .65rem; border: 1px solid var(--border); border-radius: .55rem; background: var(--panel); }
  .pack-list summary { cursor: pointer; }
  .pack-list img { object-fit: contain; }
  .pack-list ul { display: grid; gap: .35rem; padding-inline-start: 1.15rem; }
</style>
