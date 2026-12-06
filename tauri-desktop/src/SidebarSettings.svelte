<script>
  import { tick } from 'svelte';
  import { canHideSidebarView, moveSidebarView, normalizeSidebar, sidebarWidth } from './sidebarPreferences.js';

  let { preferences, apply } = $props();
  let list = $state(null);
  let status = $state('');

  function save(next, message) {
    status = apply(normalizeSidebar(next)) ? message
      : 'Réglages appliqués pour cette session. Enregistrement indisponible.';
  }

  async function move(view, offset, index) {
    const next = moveSidebarView(preferences, view, offset);
    if (next === preferences) return;
    save(next, `${view} · position ${index + offset + 1}.`);
    await tick();
    const row = list?.children[index + offset];
    (row?.querySelector(`button[data-direction="${offset}"]:enabled`) ?? row?.querySelector('button:enabled'))?.focus();
  }

  function rename(view, input) {
    const next = normalizeSidebar({ ...preferences, labels: { ...preferences.labels, [view]: input.value } });
    input.value = next.labels[view] ?? '';
    save(next, 'Libellé enregistré.');
  }

  function setVisible(view, shown) {
    const hidden = shown ? preferences.hidden.filter(item => item !== view) : [...preferences.hidden, view];
    save({ ...preferences, hidden }, shown ? `${view} est affiché.` : `${view} est masqué.`);
  }
</script>

<details class="sidebar-settings inventory-detail">
  <summary>Barre latérale</summary>
  <div class="sidebar-size">
    <label for="sidebar-width-control">Largeur développée</label>
    <input id="sidebar-width-control" type="range" min={sidebarWidth.min} max={sidebarWidth.max}
      value={preferences.width} aria-valuetext={preferences.width + ' pixels'}
      onchange={(event) => save({ ...preferences, width: event.currentTarget.valueAsNumber, compact: false }, 'Largeur enregistrée.')}>
    <span aria-hidden="true">{preferences.width} px</span>
  </div>
  <ol bind:this={list}>
    {#each preferences.order as view, index (view)}
      <li>
        <strong>{view}</strong>
        <input type="text" maxlength="24" aria-label={'Libellé · ' + view}
          placeholder={view} value={preferences.labels[view] ?? ''} onchange={(event) => rename(view, event.currentTarget)}>
        {#if canHideSidebarView(view)}
          <label><input type="checkbox" checked={!preferences.hidden.includes(view)}
            aria-label={'Afficher · ' + view} onchange={(event) => setVisible(view, event.currentTarget.checked)}> Afficher</label>
        {/if}
        <div class="order-controls">
          <button type="button" data-direction="-1" aria-label={'Monter · ' + view}
            disabled={index === 0} onclick={() => move(view, -1, index)}>↑</button>
          <button type="button" data-direction="1" aria-label={'Descendre · ' + view}
            disabled={index === preferences.order.length - 1} onclick={() => move(view, 1, index)}>↓</button>
        </div>
      </li>
    {/each}
  </ol>
  <button type="button" onclick={() => save(null, 'Barre latérale rétablie.')}>Rétablir la barre latérale</button>
  <p role="status">{status}</p>
</details>

<style>
  .sidebar-settings { display: block; }
  summary { cursor: pointer; font-weight: 650; }
  .sidebar-size { display: flex; flex-wrap: wrap; align-items: center; gap: .5rem; margin-block: .75rem; }
  ol { padding-inline-start: 1.5rem; }
  li { margin-block: .5rem; }
  strong { display: inline-block; min-inline-size: 13rem; }
  li > input { max-inline-size: 100%; }
  label { margin-inline: .5rem; white-space: nowrap; }
  .order-controls { display: inline-flex; gap: .25rem; }
  p:empty { margin: 0; }
</style>
