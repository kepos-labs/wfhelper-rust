<script>
  import SidebarSettings from './SidebarSettings.svelte';
  import {
    corners, palettes, getAppearance, getStyle, getTextScale, saveAppearance, saveStyle, saveTextScale, textScaleRange,
  } from './appearanceSettings.js';

  let { sidebar, applySidebar, onOverlays } = $props();
  const tabs = [['theme', 'Thème'], ['colors', 'Couleurs'], ['overlays', 'Overlays'], ['sidebar', 'Barre latérale']];
  const key = 'wfhelper-rust:settings-appearance-tab';
  const warning = 'Modification appliquée pour cette session. Enregistrement indisponible.';
  function initialTab() {
    try { return tabs.find(([id]) => id === localStorage.getItem(key))?.[0] ?? 'theme'; }
    catch { return 'theme'; }
  }
  let tab = $state(initialTab());
  let theme = $state(getAppearance());
  let scale = $state(getTextScale());
  let style = $state(getStyle());
  let status = $state('');

  function selectTab(next) {
    tab = next;
    try { localStorage.setItem(key, next); } catch { status = warning; }
  }
  function changeStyle(changes) {
    style = { ...style, ...changes };
    status = saveStyle(style) ? '' : warning;
  }
  function setScale(value) {
    scale = value;
    status = saveTextScale(value) ? '' : warning;
  }
  function reset() {
    theme = 'system';
    scale = textScaleRange.defaultValue;
    const saved = [saveAppearance(theme), saveTextScale(scale), saveStyle({})];
    style = getStyle();
    status = saved.every(Boolean) ? 'Apparence rétablie.' : warning;
  }
</script>

<div class="settings-tabs sub-tabs" role="group" aria-label="Rubriques de l’apparence" data-appearance-tabs>
  {#each tabs as [id, label]}
    <button type="button" aria-pressed={tab === id} data-appearance-tab={id} onclick={() => selectTab(id)}>{label}</button>
  {/each}
</div>
<div class="appearance-settings" data-appearance-panel={tab}>
  {#if tab === 'theme'}
    <article>
      <h2 id="appearance-title">Préréglages</h2>
      <label class="row" for="appearance-scheme">Thème
        <select id="appearance-scheme" value={theme} onchange={event => {
          theme = event.currentTarget.value;
          status = saveAppearance(theme) ? '' : warning;
        }}>
          <option value="system">Thème du système</option>
          <option value="light">Clair</option>
          <option value="dark">Sombre</option>
        </select>
      </label>
      <button type="button" class="reset" onclick={reset}>Rétablir l’apparence par défaut</button>
    </article>
    <article>
      <h2>Style</h2>
      <div class="row">Angles
        <div role="group" aria-label="Angles" class="segments">
          {#each corners as [id, label]}
            <button type="button" aria-pressed={style.corners === id} onclick={() => changeStyle({ corners: id })}>{label}</button>
          {/each}
        </div>
      </div>
    </article>
    <article>
      <h2><label for="appearance-text-scale">Taille du texte</label></h2>
      <div class="row">
        <input id="appearance-text-scale" type="range"
          min={textScaleRange.min} max={textScaleRange.max} step={textScaleRange.step}
          value={scale} aria-valuetext={`${scale} %`} oninput={event => setScale(event.currentTarget.valueAsNumber)} />
        <span aria-hidden="true">{scale} %</span>
      </div>
      <button type="button" disabled={scale === textScaleRange.defaultValue}
        onclick={() => setScale(textScaleRange.defaultValue)}>Rétablir 100 %</button>
    </article>
  {:else if tab === 'colors'}
    <article>
      <h2>Couleur d’accentuation</h2>
      <div class="swatches" role="group" aria-label="Couleur d’accentuation">
        {#each palettes as [id, label, light, dark]}
          <button type="button" aria-pressed={style.palette === id} onclick={() => changeStyle({ palette: id })}>
            <i aria-hidden="true" style:background={`light-dark(${light}, ${dark})`}></i>{label}
          </button>
        {/each}
      </div>
      <label class="row">Contraste renforcé
        <input type="checkbox" checked={style.contrast} onchange={event => changeStyle({ contrast: event.currentTarget.checked })} />
      </label>
      <p>Renforce les textes secondaires et les bordures.</p>
    </article>
  {:else if tab === 'overlays'}
    <article>
      <h2>Personnalisation des overlays</h2>
      <p>Règle la position, la taille et l’opacité des panneaux dans les réglages des overlays.</p>
      <button type="button" onclick={onOverlays}>Personnaliser les overlays</button>
    </article>
  {:else}
    <SidebarSettings preferences={sidebar} apply={applySidebar} />
  {/if}
</div>
{#if status}<p role="status">{status}</p>{/if}

<style>
  .sub-tabs { display: flex; flex-wrap: wrap; border-bottom: 1px solid var(--border); margin-bottom: .85rem; }
  .sub-tabs button { padding: .6rem 1rem; color: var(--muted); border: 0; border-bottom: 3px solid transparent; border-radius: 0; background: transparent; }
  .sub-tabs button:hover, .sub-tabs button[aria-pressed=true] { color: inherit; }
  .sub-tabs button[aria-pressed=true] { border-color: currentColor; }
  [data-appearance-panel=theme] { columns: 3 320px; column-gap: .85rem; }
  article { break-inside: avoid; margin: 0 0 .85rem; padding: 1rem; background: var(--panel); border: 1px solid var(--border); border-radius: .75rem; }
  h2 { font: 600 max(16px,1rem)/1.45 var(--electron-display); margin: 0 0 .625rem; }
  p, .row { color: var(--muted); font-size: var(--type-small); }
  .row, .swatches, .segments { display: flex; flex-wrap: wrap; align-items: center; gap: .45rem; }
  .row { justify-content: space-between; gap: .7rem; margin-block: .8rem; }
  input[type=range] { flex: 1; min-width: 6rem; }
  input { accent-color: var(--accent); }
  select, button { max-width: 100%; font-size: var(--type-small); }
  .reset { color: var(--electron-danger); }
  .swatches button { display: flex; align-items: center; gap: .5rem; }
  i { width: 1rem; height: 1rem; border-radius: 50%; }
  article button[aria-pressed=true] { color: var(--accent); background: var(--selected); border-color: var(--accent); }
</style>
