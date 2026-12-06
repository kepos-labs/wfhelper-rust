<script>
  import { remaining, worldDate } from './worldDisplay.js';

  let { rotation, now, onEquipment, onSources } = $props();
  const active = $derived(rotation?.start <= now && now < rotation.end);
  const announced = $derived((rotation?.announced ?? []).filter(entry => entry.end > now));
  const number = new Intl.NumberFormat('fr-FR');

  function recoverImage(event, item) {
    const image = event.currentTarget;
    if (item.fallbackImage && image.getAttribute('src') !== item.fallbackImage) image.src = item.fallbackImage;
    else image.hidden = true;
  }
</script>

<section aria-labelledby="resurgence-title">
  <h2 id="resurgence-title">Résurgence Prime</h2>
  {#if active}
    <p>{rotation.location ?? 'Bazar de Maroo'} · Fin dans {remaining(rotation.end, now)}</p>
    <div class="resurgence-grid">
      {#each rotation.featured ?? [] as item (item.id)}
        <details>
          <summary>
            {#if item.image || item.fallbackImage}
              <img src={item.image ?? item.fallbackImage} alt="" width="80" height="80" loading="lazy"
                onerror={(event) => recoverImage(event, item)}>
            {/if}
            <strong>{item.name}</strong>
            {#if item.owned != null}<span>{item.owned ? 'Possédé' : 'Non possédé'}</span>{/if}
          </summary>
          {#if item.aya != null || item.regalAya != null}
            <p>{[item.aya == null ? '' : number.format(item.aya) + ' Aya',
              item.regalAya == null ? '' : number.format(item.regalAya) + ' Aya raffiné'].filter(Boolean).join(' · ')}</p>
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
      {:else}
        <p>Aucun équipement Prime identifié dans cette rotation.</p>
      {/each}
    </div>
  {:else if rotation?.start > now}
    <p>Début dans {remaining(rotation.start, now)}.</p>
  {:else if rotation}
    <p>Rotation terminée · actualise le relevé pour connaître la suivante.</p>
  {:else}
    <p>Rotation indisponible dans ce relevé.</p>
  {/if}
  {#if announced.length}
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
  .resurgence-grid details { min-inline-size: 0; padding: .6rem; border: 1px solid var(--border); border-radius: .55rem; background: var(--panel); }
  .resurgence-grid summary { display: grid; gap: .35rem; justify-items: center; text-align: center; cursor: pointer; }
  .resurgence-grid img { object-fit: contain; }
  .resurgence-grid p { margin-block-end: 0; }
  .equipment-actions { display: grid; gap: .35rem; margin-block-start: .45rem; }
  .resurgence-grid span { font-size: .82rem; }
  .announced { margin-block-start: .65rem; }
  .announced summary { cursor: pointer; }
</style>
