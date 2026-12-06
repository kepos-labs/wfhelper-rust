<script>
  import { invoke } from '@tauri-apps/api/core';
  import { decodeMasteryPins, masteryPinKey } from './masteryPins.js';
  import { sacrificeProtection, sacrificeReservation } from './syndicateReservations.js';

  let { item, inventoryRevision, stockFresh, recipeProtection } = $props();
  const number = new Intl.NumberFormat('fr-FR');
  let busy = $state(false);
  let reservationError = $state('');
  let reports = $state.raw(null);
  const manual = $derived.by(() => {
    if (!stockFresh) return null;
    try {
      return sacrificeProtection(item, localStorage.getItem('wfhelper.inventory.protection'),
        localStorage.getItem('wfhelper.inventory.defaultReserve'));
    } catch { return null; }
  });
  const foundry = $derived(stockFresh ? sacrificeReservation(reports?.foundry, item.id, inventoryRevision) : null);
  const mastery = $derived(stockFresh ? sacrificeReservation(reports?.mastery, item.id, inventoryRevision) : null);
  const automatic = $derived(stockFresh ? recipeProtection : null);

  async function loadReservations() {
    if (busy || !stockFresh) return;
    busy = true;
    reservationError = '';
    try {
      let pins = null;
      try { pins = decodeMasteryPins(localStorage.getItem(masteryPinKey)); } catch {}
      const [foundryResult, masteryResult] = await Promise.allSettled([
        invoke('foundry_snapshot'),
        pins?.ids.length ? invoke('mastery_snapshot', { objectiveIds: pins.ids }) : null,
      ]);
      const stock = foundryResult.status === 'fulfilled' ? foundryResult.value : null;
      const plan = masteryResult.status === 'fulfilled' ? masteryResult.value : null;
      reports = {
        foundry: stock && {
          revision: stock.source_revision, lines: stock.shopping?.lines ?? [],
          incomplete: Boolean(stock.goals.length && !stock.shopping) || stock.warnings.length > 0,
        },
        mastery: plan && {
          revision: plan.source_revision, lines: plan.objective_materials?.requirements ?? [],
          incomplete: !plan.objective_materials || Boolean(plan.warning || plan.objective_materials.error
            || plan.objective_materials.unavailable.length),
        },
        hasMasteryGoals: pins == null || pins.ids.length > 0,
      };
    } catch {
      reports = null;
      reservationError = 'Le calcul des réservations est indisponible.';
    } finally { busy = false; }
  }
</script>

{#snippet objective(label, claim)}
  <li>{label} ·
    {#if claim}
      {number.format(claim.reserved)} réservés{claim.missing > 0n ? ' · ' + number.format(claim.missing) + ' manquants' : ''}.
    {:else}
      Réservations indisponibles pour cet instantané.
    {/if}
  </li>
{/snippet}

<details>
  <summary>Stock protégé ou réservé{manual?.reserved > 0n ? ' · ' + number.format(manual.reserved) + ' protégés' : ''}{automatic?.required > 0 ? ' · équipement non maîtrisé' : ''}</summary>
  {#if manual}
    <p>Protection d’inventaire · {number.format(manual.reserved)} protégés · {number.format(manual.free)} hors protection.</p>
    {#if manual.free < BigInt(item.count) && manual.reserved > 0n}
      <p>Le stock hors protection ne couvre pas ce sacrifice.</p>
    {/if}
  {:else}
    <p>Protection d’inventaire à confirmer.</p>
  {/if}
  {#if automatic?.required > 0}
    <p>Équipement non maîtrisé · {number.format(automatic.protected)} exemplaire(s) conservé(s) sur {number.format(automatic.required)} requis.</p>
    <ul>
      {#each automatic.claims as claim}
        <li>{claim.names.join(' → ')} · {number.format(claim.copies)}</li>
      {/each}
    </ul>
  {:else if automatic == null}
    <p>Les besoins des recettes d’équipement non maîtrisé restent à confirmer.</p>
  {/if}
  <button type="button" aria-disabled={busy || !stockFresh} onclick={loadReservations}>
    {reports ? 'Recalculer les réservations' : 'Calculer les réservations'}
  </button>
  <div role="status">
  {#if busy}<p>Calcul des réservations…</p>{/if}
  {#if reservationError}<p>{reservationError}</p>{/if}
  {#if reports}
    <ul>
      {@render objective('Fonderie', foundry)}
      {#if reports.hasMasteryGoals}{@render objective('Maîtrise', mastery)}{/if}
    </ul>
    {#if (foundry?.reserved ?? 0n) > 0n || (mastery?.reserved ?? 0n) > 0n}
      <p>Un même exemplaire peut figurer dans plusieurs réservations.</p>
    {/if}
  {/if}
  </div>
</details>
