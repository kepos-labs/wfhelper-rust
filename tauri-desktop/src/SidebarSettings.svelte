<script>
  import { tick } from 'svelte';
  import { canHideSidebarView, moveSidebarView, normalizeSidebar, sidebarWidth } from './sidebarPreferences.js';
  import { exportSidebar, parseSidebarTransfer, sidebarTransferLimit } from './sidebarTransfer.js';

  let { preferences, apply } = $props();
  let list = $state(null);
  let status = $state('');
  let preview = $state.raw(null);
  let invalidFile = $state('');
  let importRevision = 0;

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

  function download() {
    const url = URL.createObjectURL(new Blob([exportSidebar(preferences)], { type: 'application/json' }));
    const link = document.createElement('a');
    link.href = url;
    link.download = 'wfhelper-navigation.json';
    link.click();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  }

  async function readImport(input) {
    const revision = ++importRevision;
    const file = input.files[0];
    input.value = '';
    preview = null;
    invalidFile = '';
    if (!file) return;
    if (file.size > sidebarTransferLimit) {
      invalidFile = 'Le fichier dépasse 64 Kio.';
      return;
    }
    try {
      const result = parseSidebarTransfer(await file.text());
      if (revision === importRevision) preview = result;
    } catch {
      if (revision === importRevision) invalidFile = 'Le fichier ne contient pas de réglages de navigation compatibles.';
    }
  }

  function confirmImport() {
    if (!preview) return;
    save(preview.preferences, 'Préférences de navigation importées.');
    preview = null;
  }
</script>

<details class="sidebar-settings inventory-detail">
  <summary>Barre latérale</summary>
  <p>Renomme, réorganise ou masque les onglets. Les réglages restent toujours accessibles.</p>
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
</details>
<article class="transfer-panel">
  <h2>Transfert de la navigation</h2>
  <p>Enregistre la disposition, les noms et la visibilité des onglets dans un fichier JSON.</p>
  <div class="sidebar-transfer">
    <button type="button" onclick={download}>Exporter la navigation</button>
    <label for="sidebar-import-file">Importer une navigation</label>
    <input id="sidebar-import-file" type="file" accept=".json,application/json"
      aria-invalid={Boolean(invalidFile)} aria-describedby={invalidFile ? 'sidebar-import-error' : undefined}
      onchange={(event) => readImport(event.currentTarget)}>
  </div>
  <p id="sidebar-import-error" role="status">{invalidFile}</p>
  {#if preview}
    <section aria-label="Aperçu de la navigation importée">
      <p>Source {preview.source} · {preview.preferences.hidden.length} onglet(s) masqué(s)
        · largeur développée {preview.preferences.width} px{preview.preferences.compact ? ' · mode réduit' : ''}</p>
      <p>{preview.preferences.order.map(view => preview.preferences.labels[view] ?? view).join(' · ')}</p>
      <button type="button" onclick={confirmImport}>Appliquer la navigation importée</button>
      <button type="button" onclick={() => { preview = null; }}>Annuler l’import</button>
    </section>
  {/if}
</article>
<p role="status">{status}</p>

<style>
  .sidebar-settings, .transfer-panel { display: block; container-type: inline-size; margin: 0 0 .85rem; padding: 1rem; border: 1px solid var(--border); border-radius: .75rem; background: var(--panel); }
  summary, h2 { font: 600 max(16px,1rem)/1.45 var(--electron-display); margin: 0; }
  summary { cursor: pointer; }
  p, label { color: var(--muted); font-size: var(--type-small); }
  .sidebar-size { display: flex; flex-wrap: wrap; align-items: center; gap: .5rem; margin-block: .75rem; }
  .sidebar-transfer { display: flex; flex-wrap: wrap; align-items: center; gap: .5rem; margin-block: .75rem; }
  .sidebar-transfer input { max-inline-size: 100%; }
  ol { padding: 0; list-style: none; }
  li { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1.3fr) 7rem auto; align-items: center; gap: .65rem; padding: .5rem 0; border-top: 1px solid var(--border); }
  strong { overflow-wrap: anywhere; font-weight: 500; }
  input { min-width: 0; max-width: 100%; accent-color: var(--accent); }
  label { display: inline-flex; align-items: center; gap: .3rem; }
  .order-controls { display: inline-flex; grid-column: -2; gap: .25rem; }
  @container (max-width: 34rem) {
    li { grid-template-columns: minmax(0,1fr) auto; }
    li > input { grid-column: 1; grid-row: 2; }
    li > label { grid-column: 2; grid-row: 1; }
  }
  p:empty { margin: 0; }
</style>
