<script>
  import { readItems, saveItemOption } from './itemPreferences.js';

  const lists = [
    ['pending', 'Masquer les schémas engagés en Fonderie'],
    ['founder', 'Masquer les équipements Fondateurs'],
  ];
  const badges = [
    ['M', 'Objets maîtrisés (M)'],
    ['C', 'Équipement parent possédé (C)'],
    ['F', 'Objets prêts à récupérer (F)'],
    ['V', 'Objets en voûte (V)'],
  ];
  let options = $state(readItems());
  let info = $state(true);
  let error = $state(false);
  function change(key, input) {
    error = !saveItemOption(key, input.checked);
    if (error) input.checked = options[key];
    else options[key] = input.checked;
  }
</script>

{#snippet controls(rows)}
  <div class="options">
    {#each rows as [key, label]}
      <label data-item-setting={key}>
        {label}
        <input type="checkbox" checked={options[key]} onchange={event => change(key, event.currentTarget)} />
      </label>
    {/each}
  </div>
{/snippet}

<div class="item-preferences" data-settings-panel="inventory">
  <article>
    <h2>Listes d’objets <button type="button" aria-label="Explication des schémas" aria-controls="pending-help"
      aria-expanded={info} onclick={() => info = !info}>i</button></h2>
    <p>Choisis les objets affichés dans Inventaire et Maîtrise.</p>
    <p id="pending-help" hidden={!info}>Un schéma reste dans les données de l’inventaire jusqu’à la récupération de l’objet fabriqué.</p>
    {@render controls(lists)}
  </article>
  <article>
    <h2>Badges</h2>
    <p>Lettres affichées sur les cartes et les lignes des objets.</p>
    {@render controls(badges)}
  </article>
</div>
{#if error}<p role="alert">Impossible d’enregistrer ce réglage.</p>{/if}

<style>
  .item-preferences { columns: 2 400px; column-gap: .85rem; }
  article { break-inside: avoid; margin: 0 0 .85rem; padding: 17px; border-radius: 13px; border: 1px solid var(--border); background: var(--panel); }
  h2 { display: flex; align-items: center; gap: .45rem; margin: 0 0 .625rem; font: 600 max(16px, 1rem)/1.45 var(--electron-display); }
  button { border: 1px solid var(--accent); color: var(--accent); background: transparent; padding: 0; border-radius: 50%; width: 1.15rem; height: 1.15rem; font: 600 .8rem/1 sans-serif; }
  p { color: var(--muted); line-height: 1.45; margin: .55rem 0; }
  #pending-help { padding-inline-start: .65rem; border-inline-start: 2px solid color-mix(in srgb, var(--accent) 70%, transparent); }
  .options { display: grid; gap: .25rem; margin-top: .8rem; }
  label { display: flex; align-items: center; justify-content: space-between; gap: .8rem; min-height: max(35px, 2.2rem); cursor: pointer; color: var(--muted); font-weight: 500; font-size: max(.9rem, 14px); }
  label:hover, label:focus-within { color: inherit; }
  input[type=checkbox] { width: 18px; height: 18px; flex: none; margin: 0; accent-color: var(--accent); cursor: pointer; }
</style>
