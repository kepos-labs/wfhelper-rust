<script>
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { decodeMasteryPins, masteredPins, masteryPinKey } from './masteryPins.js';
  import { masteryGoalSummary, masteryObjectiveRows } from './masteryPlanner.js';
  import { watchMasteryInventory } from './masteryInventoryWatch.js';

  let { limit, children } = $props();
  const count = new Intl.NumberFormat('fr-FR');
  let saved = $state.raw({ ids: [], keep: [] });
  let snapshot = $state.raw(null);
  let busy = $state(false);
  let warning = $state('');
  let closed = false;
  const trusted = $derived(snapshot?.source != null && !snapshot?.warning);
  const completed = $derived(new Set(masteredPins(saved, snapshot?.collection ?? [], trusted).map(item => item.id)));
  const rows = $derived(masteryObjectiveRows(saved.ids.filter(id => !completed.has(id)), snapshot?.collection));
  const summary = $derived(masteryGoalSummary(rows, snapshot?.objective_materials?.goals, trusted));

  function readPins() {
    try {
      saved = decodeMasteryPins(localStorage.getItem(masteryPinKey));
      warning = '';
    } catch { warning = 'Les objectifs épinglés ne peuvent pas être lus.'; }
  }

  export async function refresh() {
    if (busy || closed || !saved.ids.length) return;
    busy = true;
    const requested = saved;
    try {
      const result = await invoke('mastery_snapshot', {
        objectiveIds: requested.ids, loadGoalRequirements: true, cachedRecipesOnly: true,
      });
      if (closed || requested !== saved) return;
      snapshot = result;
      warning = result.warning ?? result.catalog_warning ?? '';
    } catch (reason) {
      if (!closed && requested === saved) {
        snapshot = null;
        warning = String(reason);
      }
    } finally {
      busy = false;
      if (!closed && requested !== saved) void refresh();
    }
  }

  onMount(() => {
    readPins();
    function sync(event) {
      if (event.key === null || event.key === masteryPinKey) {
        readPins();
        snapshot = null;
        void refresh();
      }
    }
    void refresh();
    const watch = watchMasteryInventory({
      snapshot: () => snapshot,
      busy: () => busy || !saved.ids.length || document.hidden,
      probe: () => invoke('inventory_source'),
      refresh,
    });
    const timer = setInterval(watch.poll, 5000);
    window.addEventListener('storage', sync);
    document.addEventListener('visibilitychange', watch.poll);
    return () => {
      closed = true;
      watch.stop();
      clearInterval(timer);
      window.removeEventListener('storage', sync);
      document.removeEventListener('visibilitychange', watch.poll);
    };
  });
</script>

<article class="mastery-goals-widget">
  {#if warning}<p class="notice" role="status">{warning}</p>{/if}
  {#if busy && !snapshot}
    <p>Lecture des objectifs…</p>
  {:else if summary.rows.length}
    <p>{count.format(summary.rows.length)} objectif(s) épinglé(s) ·
      {summary.ready == null ? 'Fabrication à confirmer' : count.format(summary.ready) + ' prêt(s) à fabriquer'}</p>
    <ul>
      {#each summary.rows.slice(0, limit) as item (item.id)}
        <li>
          <strong>{item.name}</strong>
          <span>{item.remaining_xp == null ? 'XP restants inconnus' : count.format(item.remaining_xp) + ' XP restants'}</span>
          {#if item.plan?.state === 'ready'}<span>Prêt à fabriquer</span>{/if}
        </li>
      {/each}
    </ul>
  {:else if !warning}
    {#if !saved.ids.length}<small>0 épinglé · 0 prêt à fabriquer</small>{/if}
    {@render children()}
  {/if}
</article>

<style>
  .mastery-goals-widget small { display: block; color: var(--muted); text-transform: uppercase; margin-bottom: 1rem; }
  .mastery-goals-widget ul { margin: .55rem 0 0; padding: 0; list-style: none; }
  .mastery-goals-widget li { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 8rem), 1fr)); gap: .25rem;
    padding: .5rem 0; border-top: 1px solid var(--border); }
  .mastery-goals-widget li span { font-size: max(12px, .88rem); color: var(--muted); }
  .mastery-goals-widget li strong { overflow-wrap: anywhere; }
</style>
