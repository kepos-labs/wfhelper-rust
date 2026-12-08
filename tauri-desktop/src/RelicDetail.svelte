<script>
  import { onMount, untrack } from 'svelte';
  import RelicImage from './RelicImage.svelte';
  import { ducatsPerPlat, rewardChance, rewardValueBreakdown } from './relicMath.js';
  import { sortRelicRewards } from './relicSort.js';

  let { relic, initialGrade, initialSquad, grades, quoteFor, quoteBusy, quoteIssue,
    onLoadQuotes, onMarket, onSources, onClose } = $props();

  let dialog = $state();
  let selectedGrade = $state(untrack(() => initialGrade));
  let players = $state(untrack(() => initialSquad));
  const options = $derived(grades.flatMap((name, index) => relic.variants[index] ? [{ name, index }] : []));
  const grade = $derived(relic.variants[selectedGrade] ? selectedGrade : options[0]?.index);
  const drops = $derived(sortRelicRewards((relic.unrefined ?? relic.variants[grade])?.rewards));
  const quote = $derived(quoteFor(relic, drops));
  const ducats = $derived(rewardValueBreakdown(drops, players, (reward) => reward.ducats ?? quote?.ducats[reward.item_id]));
  const platinum = $derived(rewardValueBreakdown(drops, players, (reward) => quote?.prices[reward.item_id]));
  const ratio = $derived(ducatsPerPlat(ducats.total, platinum.total));
  const number = new Intl.NumberFormat('fr-FR', { maximumFractionDigits: 2 });
  const rarities = { Common: 'Commune', Uncommon: 'Peu commune', Rare: 'Rare' };
  const format = (value) => value == null ? 'Indisponible' : number.format(value);

  onMount(() => dialog.showModal());

  function openReward(action, reward) {
    dialog.close();
    action({ id: reward.item_id, name: reward.name });
  }
</script>

<dialog aria-labelledby="relic-detail-title" bind:this={dialog} onclose={onClose}>
  <header>
    <div>
      <h1 id="relic-detail-title">{relic.name}</h1>
      <p>{relic.vaulted === true ? 'Archivée' : relic.vaulted === false ? 'Non archivée' : 'Disponibilité inconnue'}</p>
    </div>
    <form method="dialog"><button>Fermer</button></form>
  </header>

  {#if relic.unrefined || options.length}
    <div class="detail-controls">
      {#if relic.unrefined}
        <p>Sans raffinement{relic.other ? ' · ' + relic.other + ' en stock' : ''}</p>
      {:else}
        <label>Raffinement
          <select value={grade} onchange={(event) => { selectedGrade = Number(event.currentTarget.value); }}>
            {#each options as { name, index } (index)}
              <option value={index}>{name} · {relic.counts[index]} en stock</option>
            {/each}
          </select>
        </label>
      {/if}
      <label>Escouade
        <select bind:value={players}>
          <option value={1}>Solo</option>
          <option value={2}>2 joueurs</option>
          <option value={3}>3 joueurs</option>
          <option value={4}>4 joueurs</option>
        </select>
      </label>
    </div>
  {/if}

  {#if drops.length}
    {#if players > 1}
      <p>L’escouade utilise le même raffinement. Chaque chance indique la probabilité de voir la récompense au moins une fois. Les contributions moyennes supposent de choisir le meilleur tirage en platines ou en ducats, selon la valeur affichée.</p>
    {/if}
    <dl class="estimates">
      <div><dt>Ducats moyens</dt><dd>{format(ducats.total)}</dd></div>
      <div><dt>Platines estimés</dt><dd>{format(platinum.total)}</dd></div>
      <div><dt>Ducats par platine</dt><dd>{format(ratio)}</dd></div>
    </dl>

    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <div class="detail-table" tabindex="0" role="region" aria-label="Récompenses de la relique">
      <table>
        <thead>
          <tr>
            <th scope="col">Récompense</th>
            <th scope="col">Chance</th>
            <th scope="col">Ducats</th>
            <th scope="col">Prix public</th>
            <th scope="col">Contribution moyenne</th>
            <th scope="col">Stock</th>
          </tr>
        </thead>
        <tbody>
          {#each drops as reward, index}
            {@const price = quote?.prices[reward.item_id]}
            {@const platinumValue = platinum.contributions[index]}
            {@const ducatValue = ducats.contributions[index]}
            <tr>
              <th scope="row">
                <div class="reward">
                  <RelicImage image={reward.image} fallback={reward.fallback_image} size={32} />
                  <div>
                    {reward.name}{#if rarities[reward.rarity]}<small>{rarities[reward.rarity]}</small>{/if}
                    {#if reward.item_id && onSources}
                      <button type="button" class="reward-action" aria-label={'Sources de butin pour ' + reward.name}
                        onclick={() => openReward(onSources, reward)}>Sources</button>
                    {/if}
                  </div>
                </div>
              </th>
              <td>{number.format(rewardChance(reward.chance, players))} %</td>
              <td>{format(reward.ducats ?? quote?.ducats[reward.item_id])}</td>
              <td>
                {price === undefined ? 'Non consulté' : price === null ? 'Indisponible' : price === 0 ? 'Non échangeable' : number.format(price) + ' p'}
                {#if reward.item_id && price !== 0 && reward.item_id !== '/Lotus/Types/Recipes/Components/FormaBlueprint'}
                  <button type="button" class="reward-action" aria-label={'Voir les offres de ' + reward.name}
                    onclick={() => openReward(onMarket, reward)}>Voir les offres</button>
                {/if}
              </td>
              <td>
                {#if platinumValue === null && ducatValue === null}
                  Indisponible
                {:else}
                  {#if platinumValue !== null}<span class="contribution">{number.format(platinumValue)} p</span>{/if}
                  {#if ducatValue !== null}<span class="contribution">{number.format(ducatValue)} d</span>{/if}
                {/if}
              </td>
              <td>
                {reward.owned === true ? 'En stock' : reward.owned === false ? 'Hors stock' : 'Inconnu'}
                {#if reward.goal_missing != null}<small>À récolter ×{reward.goal_missing}</small>{/if}
                {#if reward.mastery_missing != null}<small>Maîtrise ×{reward.mastery_missing}</small>{/if}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>

    {#if drops.some((reward) => reward.item_id)}
      <div class="detail-quotes">
        <button type="button" disabled={quoteBusy} onclick={() => onLoadQuotes(drops, quote?.complete)}>
          {quoteBusy ? 'Consultation…' : quote?.complete ? 'Actualiser les prix' : 'Charger les prix'}
        </button>
        {#if quote}<p>{quote.sourceLabel} · consultation la plus ancienne à {quote.observed}</p>{/if}
      </div>
    {/if}
    {#if quoteIssue}<p class="notice" role="status">{quoteIssue}</p>{/if}
  {:else}
    <p>Table de récompenses indisponible.</p>
  {/if}
</dialog>

<style>
  dialog { box-sizing: border-box; inline-size: min(58rem, calc(100% - 2rem)); max-block-size: calc(100% - 2rem); padding: 1.25rem; border: 1px solid var(--border); border-radius: .6rem; background: var(--panel); color: inherit; }
  dialog:modal { overscroll-behavior: contain; }
  dialog::backdrop { background: rgb(0 0 0 / 55%); overflow: hidden; overscroll-behavior: contain; }
  header, .detail-controls, .detail-quotes { display: flex; flex-wrap: wrap; align-items: end; gap: .75rem; }
  header { align-items: start; justify-content: space-between; margin-block-end: 1rem; }
  h1 { margin: 0; font-size: 1.25rem; overflow-wrap: anywhere; }
  label { display: grid; gap: .25rem; color: var(--muted); }
  .estimates { display: flex; flex-wrap: wrap; gap: .75rem 1.5rem; }
  .estimates dt, small { color: var(--muted); }
  .estimates dd { margin: .2rem 0 0; font-variant-numeric: tabular-nums; }
  .detail-table { overflow: auto; border: 1px solid var(--border); border-radius: .4rem; }
  table { width: 100%; border-collapse: separate; border-spacing: 0; }
  th, td { padding: .5rem .65rem; text-align: start; }
  thead { background: var(--control); }
  tbody tr + tr > * { border-block-start: 1px solid var(--border); }
  tbody th { position: sticky; inset-inline-start: 0; min-inline-size: 8rem; background: var(--panel); font-weight: 500; }
  td { font-variant-numeric: tabular-nums; }
  .reward { display: flex; align-items: center; gap: .4rem; }
  small, .reward-action { display: block; margin-block-start: .2rem; }
  .contribution { display: block; white-space: nowrap; }
  .detail-quotes { margin-block-start: .85rem; align-items: center; }
</style>
