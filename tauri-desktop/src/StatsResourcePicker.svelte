<script>
  // StatResourcePicker.svelte (Electron) adapted to History's stored selection.
  let { resources, selected, onSelect } = $props();
  let dialog;
  let backdropPressed = false;
  const checked = $derived(new Set(selected));

  export function showModal() {
    dialog.showModal();
  }

  function toggle(id) {
    onSelect(checked.has(id) ? selected.filter(key => key !== id) : [...selected, id]);
  }
</script>

<dialog bind:this={dialog} aria-labelledby="history-picker-title" aria-describedby="history-picker-hint"
  onpointerdown={event => backdropPressed = event.target === dialog}
  onpointerup={event => {
    if (backdropPressed && event.target === dialog) dialog.close();
    backdropPressed = false;
  }}>
  <div data-stat-resource-picker>
    <div class="picker-heading">
      <div>
        <h2 id="history-picker-title">Ressources affichées</h2>
        <span id="history-picker-hint">Choisis les graphiques à afficher. Le suivi reste actif pour toutes les ressources.</span>
      </div>
      <div class="actions">
        <button type="button" onclick={() => onSelect(resources.map(([id]) => id))}>Tout sélectionner</button>
        <button type="button" onclick={() => onSelect(null)}>Réinitialiser</button>
        <button type="button" onclick={() => dialog.close()}>Fermer</button>
      </div>
    </div>
    <div class="options">
      {#each resources as [id, label] (id)}
        <label>
          <input type="checkbox" checked={checked.has(id)} data-stat-resource={id} onchange={() => toggle(id)} />
          <span>{label}</span>
        </label>
      {/each}
    </div>
  </div>
</dialog>

<style>
  dialog {
    --edge: light-dark(var(--border), rgb(212 168 67 / .1));
    background: transparent;
    border: 0;
    color: var(--muted);
    padding: 0;
    max-width: 90vw;
    font: inherit;
    font-size: var(--type-small);
    line-height: 1rem;
  }
  dialog::backdrop { background: rgb(0 0 0 / .6); }
  [data-stat-resource-picker] {
    display: flex;
    flex-direction: column;
    gap: .75rem;
    width: min(46rem, 90vw);
    max-height: 80vh;
    padding: 1rem;
    background: var(--panel);
    border: 1px solid light-dark(var(--border), rgb(212 168 67 / .25));
    border-radius: .78rem;
    overflow: auto;
  }
  .picker-heading {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: .75rem;
    flex: none;
    color: light-dark(var(--muted), #8d9ab3);
  }
  h2 {
    margin: 0 0 .25rem;
    font-family: inherit;
    font-size: max(12px, .875rem);
    font-weight: 600;
    line-height: 1.25rem;
    letter-spacing: .025em;
    text-transform: uppercase;
  }
  .actions { display: flex; flex: none; gap: .5rem; color: var(--muted); }
  .options {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 11rem), 1fr));
    gap: .5rem;
    overflow-y: auto;
  }
  label, button {
    border: 1px solid var(--edge);
    border-radius: .42rem;
    cursor: pointer;
    transition: color .15s, border-color .15s;
  }
  button { padding: .25rem .625rem; background: var(--panel); }
  label {
    display: flex;
    align-items: center;
    gap: .5rem;
    background: var(--control);
    padding: .375rem .625rem;
  }
  label span { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  label:hover, button:hover { color: var(--accent); border-color: var(--accent); }
  input {
    appearance: none;
    display: grid;
    place-content: center;
    flex: none;
    width: 1rem;
    height: 1rem;
    margin: 0;
    padding: 0;
    border: 1px solid var(--edge);
    border-radius: .28rem;
    cursor: pointer;
  }
  input:checked { background: var(--accent); border-color: var(--accent); }
  input:checked::after {
    content: "";
    box-sizing: border-box;
    width: .55rem;
    height: .3rem;
    border: 2px solid var(--sidebar);
    border-top: 0;
    border-right: 0;
    transform: translateY(-15%) rotate(-45deg);
  }
  input:focus-visible { outline-offset: 1px; }
  @media (max-width: 43rem) {
    .picker-heading { flex-wrap: wrap; }
    .actions { flex: auto; flex-wrap: wrap; }
  }
</style>
