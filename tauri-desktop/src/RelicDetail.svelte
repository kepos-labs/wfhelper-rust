<script>
  import { onMount, untrack } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import RelicImage from './RelicImage.svelte';
  import RelicSummary from './RelicSummary.svelte';
  import SegmentedControl from './SegmentedControl.svelte';
  import { ducatsPerPlat, rewardChance, rewardValueBreakdown } from './relicMath.js';
  import { sortRelicRewards } from './relicSort.js';

  let { relic, stockKnown = true, initialGrade, initialSquad, grades, quoteFor, quoteBusy, quoteIssue,
    onLoadQuotes, onMarket, onSources, onClose } = $props();

  let dialog = $state();
  let selectedGrade = $state(untrack(() => initialGrade));
  let players = $state(untrack(() => initialSquad));
  const options = $derived(grades.flatMap((name, index) => relic.variants[index] ? [{ name, index }] : []));
  const grade = $derived(relic.variants[selectedGrade] ? selectedGrade : options[0]?.index);
  const variant = $derived(relic.unrefined ?? relic.variants[grade]);
  const drops = $derived(sortRelicRewards(variant?.rewards));
  const hasRewards = $derived(relic.unrefined?.rewards?.length > 0
    || relic.variants.some(entry => entry?.rewards?.length > 0));
  const projection = $derived(variant?.id ?? (!hasRewards ? relic.id : null));
  const itemId = $derived(projection?.startsWith('/Lotus/') ? projection : null);
  let wikiError = $state('');
  const viewKey = 'wf_relic_view';
  let preference = $state(readPreference());
  const simple = $derived(Boolean(itemId) && (!hasRewards || preference === 'simple'));

  function readPreference() {
    try { return localStorage.getItem(viewKey); }
    catch { return null; }
  }

  function chooseView(view) {
    selectedReward = null;
    preference = view;
    try { localStorage.setItem(viewKey, view); } catch {}
  }

  async function openWiki() {
    wikiError = '';
    const page = / Relic$/i.test(relic.name) ? relic.name : relic.name + ' Relic';
    try { await invoke('wiki_open_page', { page, relic: true }); }
    catch { wikiError = 'Impossible d’ouvrir le Wiki.'; }
  }

  const quote = $derived(quoteFor(relic, drops));
  const ducats = $derived(rewardValueBreakdown(drops, players, (reward) => reward.ducats ?? quote?.ducats[reward.item_id]));
  const platinum = $derived(rewardValueBreakdown(drops, players, (reward) => quote?.prices[reward.item_id]));
  const ratio = $derived(ducatsPerPlat(ducats.total, platinum.total));
  const number = new Intl.NumberFormat('fr-FR', { maximumFractionDigits: 2 });
  import { relicIcons as tierImages } from './relicIcons.js';
  const average = new Intl.NumberFormat('fr-FR', { minimumFractionDigits: 1, maximumFractionDigits: 1 });
  const squadOptions = [[1, 'Solo'], [2, '2J'], [3, '3J'], [4, '4J']];
  const rarities = { Common: 'Commune', Uncommon: 'Peu commune', Rare: 'Rare' };
  const selectedLabel = $derived(relic.unrefined ? 'Sans raffinement' : grades[grade]);
  let selectedReward = $state.raw(null);
  let rewardTrigger;
  // Snapshots recreate every row. The same item can drop in several quantities.
  const reward = $derived(selectedReward && drops.find(row =>
    row.item_id === selectedReward.item_id && row.name === selectedReward.name));
  const price = $derived(reward && quote?.prices[reward.item_id]);

  function selectReward(row, event) {
    selectedReward = reward === row ? null : row;
    rewardTrigger = event.currentTarget;
  }

  function closeReward() {
    selectedReward = null;
    if (rewardTrigger?.isConnected) rewardTrigger.focus({ preventScroll: true });
  }

  function cancelDialog(event) {
    if (!simple && reward) {
      event.preventDefault();
      closeReward();
    }
  }

  onMount(() => dialog.showModal());

  function openReward(action, reward) {
    dialog.close();
    action({ id: reward.item_id, name: reward.name });
  }
</script>

<svelte:window onstorage={(event) => {
  if (event.key === viewKey || event.key === null) preference = readPreference();
}} />

<dialog aria-labelledby="relic-detail-title" class:simple class:expanded={!simple && reward != null} oncancel={cancelDialog} bind:this={dialog} onclose={onClose}>
  <div class="relic-main">
  <header>
    <div class="art"><RelicImage image={relic.image} fallback={tierImages[relic.era]} size={simple ? 108 : 48} /></div>
    <div>
      <h1 id="relic-detail-title">{relic.name}</h1>
      <div class="stock">
      <span class="availability" class:archived={relic.vaulted === true} class:active={relic.vaulted === false}>
        {relic.vaulted === true ? 'Archivée' : relic.vaulted === false ? 'Non archivée' : 'Disponibilité inconnue'}
      </span>
      {#if !stockKnown}
        <span class="count">Stock inconnu</span>
      {:else if !simple}
        {#each grades as label, index}
          {#if relic.counts[index] > 0}<span class="count">{label} ×{relic.counts[index]}</span>{/if}
        {/each}
        {#if relic.other > 0}<span class="count">×{relic.other}</span>{/if}
      {/if}
      </div>
    </div>
    <div class="actions">
      {#if itemId && hasRewards}
        <SegmentedControl label="Vue de la relique" value={simple ? 'simple' : 'detailed'}
          options={ [['simple', 'Simple'], ['detailed', 'Détaillée']] } onChange={chooseView} />
      {/if}
      <button type="button" onclick={openWiki}>Wiki</button>
      <form method="dialog"><button aria-label="Fermer">×</button></form>
    </div>
  </header>
  {#if wikiError}<p role="status">{wikiError}</p>{/if}

  {#if simple}
    {#key itemId}
      <RelicSummary id={itemId} refinement={selectedLabel} />
    {/key}
  {:else}
    {#if relic.unrefined || options.length}
      {#if relic.unrefined}
        <p>Sans raffinement</p>
      {:else}
        <div class="grades" role="group" aria-label="Raffinement">
          {#each options as { name, index } (index)}
            <button type="button" aria-pressed={index === grade} title={stockKnown && Number.isFinite(relic.counts[index]) ? relic.counts[index] + ' en stock' : 'Stock inconnu'}
              onclick={() => { selectedReward = null; selectedGrade = index; }}>{name}</button>
          {/each}
        </div>
      {/if}
      <div class="squad">
        <span>Escouade</span>
        <SegmentedControl label="Escouade" value={players} options={squadOptions}
          onChange={size => { players = size; }} />
      </div>
    {/if}

    {#if drops.length}
      <section class="rewards-list" aria-label="Récompenses de la relique">
        <div class="reward-row headings" aria-hidden="true">
          <span></span><span>Objet</span><span>Chance</span><span>Prix</span><span>Ducats</span><span>V. moy.</span>
        </div>
        {#each drops as row, index}
          {@const unitPrice = quote?.prices[row.item_id]}
          {@const value = row.ducats ?? quote?.ducats[row.item_id]}
          {@const plat = platinum.contributions[index]}
          {@const ducat = ducats.contributions[index]}
          <button type="button" class="reward-row" aria-expanded={reward === row}
            aria-controls={reward === row ? 'relic-reward-panel' : undefined}
            onclick={(event) => selectReward(row, event)}>
            <span class="rarity" data-rarity={row.rarity} title={rarities[row.rarity] ?? 'Rareté inconnue'}>
              {row.rarity?.charAt(0) ?? '?'}
            </span>
            <span class="reward-name" title={row.displayName ?? row.name}>{row.displayName ?? row.name}</span>
            <span><span class="sr-only">Chance </span>{number.format(rewardChance(row.chance, players))} %</span>
            <span class:priced={unitPrice > 0} title={unitPrice === undefined ? 'Non consulté' : unitPrice === null ? 'Indisponible' : undefined}>
              <span class="sr-only">Prix </span>{unitPrice == null ? '–' : number.format(unitPrice) + 'p'}
            </span>
            <span><span class="sr-only">Ducats </span>{value == null ? '–' : number.format(value) + 'd'}</span>
            <span class="contributions">
              <span class="sr-only">Contribution moyenne </span>
              {#if plat !== null}~{average.format(plat)}p{/if}{#if plat !== null && ducat !== null} | {/if}{#if ducat !== null}{average.format(ducat)}d{/if}
              {#if plat === null && ducat === null}–{/if}
            </span>
          </button>
        {/each}
      </section>
      <p class="estimates">
        Valeur estimée ({selectedLabel}, {players === 1 ? 'solo' : players + ' joueurs'}) ·
        <strong>{platinum.total == null ? '–' : average.format(platinum.total)}</strong> platines |
        <strong>{ducats.total == null ? '–' : average.format(ducats.total)}</strong> ducats
        {#if ratio !== null} · {number.format(ratio)} ducats par platine{/if}
      </p>
      {#if players > 1}
        <details class="odds">
          <summary>Calcul en escouade</summary>
          <p>Chaque chance indique la probabilité de voir la récompense au moins une fois avec le même raffinement. Les contributions moyennes supposent de choisir le meilleur tirage en platines ou en ducats, selon la valeur affichée.</p>
        </details>
      {/if}
      {#if drops.some(row => row.item_id)}
        <div class="detail-quotes">
          <button type="button" disabled={quoteBusy} onclick={() => onLoadQuotes(drops, quote?.complete)}>
            {quoteBusy ? 'Consultation…' : quote?.complete ? 'Actualiser les prix' : 'Charger les prix'}
          </button>
          {#if quote}<p>{quote.sourceLabel}{#if quote.observed} · Plus ancienne cotation du {quote.observed}{/if}</p>{/if}
        </div>
      {/if}
      {#if quoteIssue}<p class="notice" role="status">{quoteIssue}</p>{/if}
    {:else}
      <p>Table de récompenses indisponible.</p>
    {/if}
  {/if}
  </div>
  {#if !simple && reward}
    <section class="reward-panel" id="relic-reward-panel" aria-labelledby="relic-reward-name">
      <header>
        <RelicImage image={reward.image} fallback={reward.fallback_image} size={48} />
        <h2 id="relic-reward-name">{reward.displayName ?? reward.name}</h2>
        <button type="button" aria-label="Fermer le détail de la récompense" onclick={closeReward}>×</button>
      </header>
      <p>{rarities[reward.rarity] ?? 'Rareté inconnue'} · {reward.owned === true ? 'En stock' : reward.owned === false ? 'Hors stock' : 'Stock inconnu'}</p>
      {#if reward.goal_missing != null}<p>À récolter ×{reward.goal_missing}</p>{/if}
      {#if reward.mastery_missing != null}<p>Maîtrise ×{reward.mastery_missing}</p>{/if}
      <p>{price === undefined ? 'Prix non consulté' : price === null ? 'Prix indisponible' : price === 0 ? 'Non échangeable' : number.format(price) + ' platines'}</p>
      {#if reward.item_id && onSources}
        <button type="button" aria-label={'Sources de butin pour ' + (reward.displayName ?? reward.name)}
          onclick={() => openReward(onSources, reward)}>Sources</button>
      {/if}
      {#if reward.item_id && onMarket && price !== 0 && reward.item_id !== '/Lotus/Types/Recipes/Components/FormaBlueprint'}
        <button type="button" aria-label={'Voir les offres de ' + (reward.displayName ?? reward.name)}
          onclick={() => openReward(onMarket, reward)}>Voir les offres</button>
      {/if}
    </section>
  {/if}
</dialog>

<style>
  dialog { box-sizing: border-box; inline-size: min(680px, calc(100% - 2rem)); max-block-size: calc(100% - 2rem); padding: 0; border: 1px solid var(--border); border-radius: .6rem; background: var(--panel); color: inherit; }
  dialog:modal { overscroll-behavior: contain; }
  dialog::backdrop { background: rgb(0 0 0 / 55%); overflow: hidden; overscroll-behavior: contain; }
  dialog.expanded[open] { display: grid; grid-template-columns: minmax(0, 680px) minmax(16rem, 1fr); inline-size: min(1200px, calc(100% - 2rem)); }
  .relic-main, .reward-panel { min-inline-size: 0; padding: 1rem; }
  .reward-panel { border-inline-start: 1px solid var(--border); overflow-wrap: anywhere; }
  .reward-panel h2 { flex: 1; margin: 0; font: 700 1.15rem var(--electron-display); }
  @media (max-width: 965px) {
    dialog.expanded[open] { grid-template-columns: minmax(0, 1fr); inline-size: min(680px, calc(100% - 2rem)); }
    .reward-panel { border-inline-start: none; border-block-start: 1px solid var(--border); }
  }
  header, .detail-quotes { display: flex; flex-wrap: wrap; align-items: center; gap: .75rem; }
  header { align-items: start; margin-block-end: .75rem; }
  dialog.simple { inline-size: min(620px, calc(100% - 2rem)); }
  .simple header { margin-block-end: 0; }
  .simple h1 { font-size: 1.4rem; }
  .art { inline-size: 48px; block-size: 48px; border-radius: .4rem; overflow: hidden; background: var(--control); }
  .simple .art { inline-size: 108px; block-size: 108px; border-radius: .65rem; }
  @media (min-width: 650px) {
    .simple { position: fixed; }
    .simple header { padding-inline-start: 120px; }
    .simple .art { position: absolute; inset-inline-start: 1rem; inset-block-start: 1rem; }
  }
  .actions { display: flex; flex-wrap: wrap; align-items: center; gap: .4rem; margin-inline-start: auto; }
  .actions :global(.eras) { margin: 0; gap: 0; }
  .actions :global(button) { font-size: var(--type-small); padding: .25rem .5rem; }
  .actions :global(.eras button[aria-pressed=true]) { background: var(--accent); color: light-dark(white, #0a0e17); }
  .stock { display: flex; gap: .3rem; align-items: center; flex-wrap: wrap; }
  .availability, .count { background: var(--control); border-radius: .35rem; padding: .12rem .35rem; font: 700 var(--type-caption)/1.5 var(--electron-display); }
  .availability { text-transform: uppercase; }
  .availability.archived { color: var(--electron-danger, var(--archived)); }
  .availability.active { color: var(--success); background: color-mix(in srgb, var(--success) 12%, transparent); }
  .count { border-radius: 999px; color: var(--muted); font-size: var(--type-small); }
  dialog h1 { margin: 0; font-size: 1.15rem; overflow-wrap: anywhere; }
  .grades, .squad, .squad :global(.eras) { display: flex; align-items: center; flex-wrap: wrap; gap: .375rem; }
  .grades button, .squad :global(button) { font: 600 var(--type-small)/1.5 var(--electron-display); color: var(--muted); }
  .grades button { padding: .5rem .75rem; }
  .grades button[aria-pressed=true], .squad :global(button[aria-pressed=true]) { border-color: var(--accent); color: var(--accent); background: var(--nav-selected); }
  .squad :global(.eras) { margin: 0; }
  .squad :global(button), .detail-quotes button { padding: .2rem .5rem; }
  .squad, .detail-quotes, .odds { color: var(--muted); font-size: var(--type-small); margin-block-start: .5rem; }
  .rewards-list { margin-block-start: .625rem; }
  .reward-row { display: grid; grid-template-columns: 30px minmax(0,1fr) 72px 78px 78px 120px; align-items: center; gap: .375rem; padding: .375rem; width: 100%; background: transparent; border: 0; color: var(--muted); font-size: var(--type-small); font-variant-numeric: tabular-nums; text-align: end; }
  .reward-row:not(:last-child, .headings) { border-block-end: 1px solid var(--border); }
  .reward-row > :nth-child(2) { text-align: start; }
  .headings { padding-block: 0; }
  .reward-row[aria-expanded=true], .reward-row:hover:not(.headings) { background: var(--control); }
  .reward-name { font-size: max(12px, .875rem); color: light-dark(#232937, #e8e4dc); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .rarity { --tone: light-dark(#835824, #c39564); display: grid; place-items: center; font-size: var(--type-small); font-weight: 700; width: 1.25rem; height: 1.25rem; border-radius: 50%; color: var(--tone); background: color-mix(in srgb, var(--tone) 15%, transparent); border: 1px solid color-mix(in srgb, var(--tone) 35%, transparent); }
  .rarity[data-rarity=Uncommon] { --tone: var(--reward-uncommon); }
  .rarity[data-rarity=Rare] { --tone: var(--reward-rare); }
  .priced, .estimates strong { color: var(--accent); font-weight: 700; }
  .estimates { margin: .625rem 0 0; padding-block-start: .5rem; border-block-start: 1px solid var(--border); font-size: max(12px, .875rem); color: var(--muted); }
  .detail-quotes p { margin: 0; }
  @media (max-width: 800px) {
    .reward-row { grid-template-columns: 24px minmax(0,1fr) 56px 60px 60px 94px; }
  }
  @media (max-width: 520px) {
    .reward-row { grid-template-columns: 1.25rem minmax(0,1fr) 3.2rem 2.4rem 3.1rem 4.5rem; gap: .2rem; }
    .reward-name { white-space: normal; overflow-wrap: anywhere; }
    .reward-row > span { overflow-wrap: anywhere; }
  }
</style>
