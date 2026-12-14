<script>
  import { tick } from 'svelte';
  import RewardCapture from './RewardCapture.svelte';

  let {
    windows, overlayPanel, chooseOverlayPanel, layoutSaving, overlayLayout = $bindable(),
    saveLayout, overlayCorners, layoutDirty, busy, layoutStatus, layoutError,
    status, error, setPreview, visible, onSources,
  } = $props();

  async function commitControl(event) {
    const form = event.currentTarget.form;
    // Let Svelte propagate the bound value and recompute the parent's dirty flag first.
    await tick();
    if (form.isConnected && layoutDirty && !layoutSaving && !busy) form.requestSubmit();
  }
</script>

<section class="settings-overlay" aria-label="Overlays">
  {#if windows}
    <RewardCapture {onSources}>
      <button type="button" disabled={busy || layoutSaving} aria-pressed={visible} onclick={() => setPreview(!visible)}>
        {visible ? 'Masquer l’aperçu' : 'Aperçu Fissures'}
      </button>
      {#if status}<p role="status">{status}</p>{/if}
      {#if error}<p class="notice" role="alert">{error}</p>{/if}
    </RewardCapture>
    <form class="overlay-layout" onsubmit={saveLayout}>
      <article>
        <h2 id="overlay-settings-title">Taille des overlays</h2>
        <label class="row">
          <span>Panneau</span>
          <select id="overlay-panel" value={overlayPanel} onchange={chooseOverlayPanel} disabled={layoutSaving || busy}>
            <option value="fissures">Fissures</option>
            <option value="relics">Reliques</option>
            <option value="rivens">Rivens</option>
          </select>
        </label>
        {#if overlayLayout}
          <label class="row">
            <span>Échelle</span>
            <span class="range">
              <input id="overlay-scale" type="range" min="75" max="150" step="5" bind:value={overlayLayout.percent}
                disabled={layoutSaving || busy} onchange={commitControl} />
              <output for="overlay-scale">{overlayLayout.percent} %</output>
            </span>
          </label>
          <label class="row">
            <span>Opacité</span>
            <span class="range">
              <input id="overlay-opacity" type="range" min="25" max="100" bind:value={overlayLayout.opacity}
                disabled={layoutSaving || busy} onchange={commitControl} />
              <output for="overlay-opacity">{overlayLayout.opacity} %</output>
            </span>
          </label>
        {/if}
      </article>
      {#if overlayLayout}
        <article>
          <h2>Position des overlays</h2>
          <p>Choisis le coin de l’écran pour le panneau sélectionné. Les récompenses restent alignées sous leurs cartes.</p>
          <label class="row">
            <span>Position</span>
            <select id="overlay-corner" bind:value={overlayLayout.corner} disabled={layoutSaving || busy} onchange={commitControl}>
              {#each overlayCorners as [value, label] (value)}<option {value}>{label}</option>{/each}
            </select>
          </label>
        </article>
      {/if}
      {#if layoutError}
        <p class="notice" role="alert">{layoutError}</p>
        {#if layoutDirty}<button disabled={layoutSaving || busy}>Enregistrer</button>{/if}
      {:else if layoutStatus && !layoutDirty}
        <p role="status">{layoutStatus}</p>
      {/if}
    </form>
  {:else}
    <article>
      <h2>Overlays en jeu</h2>
      <p>Les overlays natifs sont disponibles sous Windows.</p>
    </article>
  {/if}
</section>

<style>
  .settings-overlay { columns: 3 400px; column-gap: .85rem; }
  .overlay-layout { display: contents; }
  .settings-overlay :global(article) {
    break-inside: avoid;
    padding: 1rem;
    margin-bottom: .85rem;
    border: 1px solid var(--border);
    border-radius: .78rem;
    background: var(--panel);
    overflow-wrap: anywhere;
  }
  .settings-overlay :global(h2) { margin: 0 0 .4rem; font: 600 max(16px, .95rem)/1.45 var(--electron-display); letter-spacing: .03em; }
  .settings-overlay :global(p) { margin: .4rem 0; font-size: var(--type-small); color: var(--muted); line-height: 1.45; }
  .settings-overlay :global(.detection p) { font-size: 1rem; margin-block: .6rem; }
  .settings-overlay :global(.detection .row) { min-height: 39px; }
  .settings-overlay :global(.notice) { color: var(--warning); }
  .settings-overlay :global(.row) {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: .1rem .7rem;
    border-radius: .42rem;
    padding: .34rem .45rem;
    margin: 0 -.45rem;
    font-weight: 500;
    font-size: max(.875rem, 14px);
    color: var(--muted);
  }
  .settings-overlay :global(.row:hover) { background: color-mix(in srgb, currentColor 6%, transparent); }
  .settings-overlay :global(.row > :first-child) { flex: 1 1 min-content; }
  .settings-overlay :global(.row > :last-child) { margin-inline-start: auto; max-width: 100%; }
  .settings-overlay :global(select) { width: auto; min-width: 0; font-size: var(--type-small); }
  .settings-overlay :global(button) { font-size: var(--type-small); }
  .range { display: flex; gap: .6rem; width: 12rem; align-items: center; }
  input[type=range] { padding: 0; accent-color: var(--accent); min-width: 0; flex: 1; }
  output { min-width: 3.7rem; text-align: right; font-size: var(--type-small); font-variant-numeric: tabular-nums; }
</style>
