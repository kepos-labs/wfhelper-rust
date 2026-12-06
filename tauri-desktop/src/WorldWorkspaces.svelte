<script>
  import { tick } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { WORLD_DETACHED_PANELS } from './worldDetached.js';

  let name = $state('');
  let entries = $state.raw(null);
  let savedStartup = $state('');
  let startup = $state('');
  let busy = $state(false);
  let status = $state('');
  let error = $state('');
  let confirmName = $state(null);
  let nameInput = $state(null);
  let cancelDelete = $state(null);

  async function perform(action, selected = null) {
    if (busy) return null;
    busy = true;
    status = error = '';
    try {
      const request = selected == null && action !== 'set_startup' ? { action } : { action, name: selected };
      const result = await invoke('world_workspaces', { request });
      entries = result.entries;
      savedStartup = result.restore_on_launch ?? '';
      startup = savedStartup;
      return result;
    } catch (reason) {
      error = String(reason);
      return null;
    } finally { busy = false; }
  }

  async function capture(event) {
    event.preventDefault();
    if (!name.trim()) {
      nameInput?.setCustomValidity('Saisis un nom.');
      nameInput?.reportValidity();
      return;
    }
    const selected = name.trim();
    if (await perform('capture', selected)) {
      status = 'Espace « ' + selected + ' » enregistré.';
      name = '';
    }
  }

  async function remove(selected) {
    if (await perform('remove', selected)) {
      confirmName = null;
      status = 'Espace « ' + selected + ' » supprimé.';
      await tick();
      nameInput?.focus();
    }
  }

  async function confirmRemoval(selected) {
    confirmName = selected;
    await tick();
    cancelDelete?.focus();
  }

  function cancelRemoval(event) {
    const row = event.currentTarget.closest('li');
    confirmName = null;
    void tick().then(() => row?.querySelector('[data-select-removal]')?.focus());
  }

  async function apply(selected) {
    if (await perform('apply', selected)) status = 'Espace « ' + selected + ' » appliqué.';
  }

  async function saveStartup(event) {
    event.preventDefault();
    const selected = startup || null;
    if (await perform('set_startup', selected)) {
      status = selected ? 'Espace « ' + selected + ' » choisi pour le démarrage.'
        : 'Restauration au démarrage désactivée.';
    }
  }

  async function closeAll() {
    if (await perform('close_all')) status = 'Panneaux Monde fermés.';
  }
</script>

<details class="world-workspaces" ontoggle={(event) => {
  if (event.currentTarget.open) void perform('list');
}}>
  <summary>Espaces de travail</summary>
  <p>Enregistre les fenêtres Monde ouvertes, leur placement et leur épinglage. Appliquer un espace ferme les autres panneaux Monde.</p>
  <form class="workspace-form" onsubmit={capture}>
    <div>
      <label for="world-workspace-name">Nom de l’espace</label>
      <input id="world-workspace-name" bind:this={nameInput} bind:value={name} name="name" maxlength="60" required
        oninput={(event) => event.currentTarget.setCustomValidity('')}>
    </div>
    <button type="submit" disabled={busy || entries == null}>Enregistrer les panneaux ouverts</button>
    <button type="button" disabled={busy || entries == null} onclick={closeAll}>Fermer les panneaux Monde</button>
  </form>
  {#if entries?.some(entry => Object.keys(entry.panels).length > 0)}
    <form class="workspace-form workspace-startup" onsubmit={saveStartup}>
      <div>
        <label for="world-workspace-startup">Espace à rouvrir au démarrage</label>
        <select id="world-workspace-startup" name="startup" bind:value={startup} disabled={busy}>
          <option value="">Aucun</option>
          {#each entries.filter(entry => Object.keys(entry.panels).length > 0) as entry (entry.name)}
            <option value={entry.name}>{entry.name}</option>
          {/each}
        </select>
      </div>
      <button type="submit" disabled={busy || startup === savedStartup}>Enregistrer le choix de démarrage</button>
    </form>
  {/if}
  {#if busy && entries == null}<p role="status">Lecture des espaces…</p>{/if}
  {#if entries?.length}
    <ul class="workspace-list">
      {#each entries as entry (entry.name)}
        <li>
          <div>
            <strong>{entry.name}</strong>
            <p>{Object.keys(entry.panels).map(id => WORLD_DETACHED_PANELS[id]?.name).filter(Boolean).join(' · ') || 'Aucun panneau'}</p>
          </div>
          <button type="button" disabled={busy} aria-label={'Appliquer ' + entry.name}
            onclick={() => apply(entry.name)}>Appliquer</button>
          {#if confirmName === entry.name}
            <button type="button" disabled={busy} aria-label={'Confirmer la suppression de ' + entry.name}
              onclick={() => remove(entry.name)}>Confirmer la suppression</button>
            <button type="button" bind:this={cancelDelete} disabled={busy} onclick={cancelRemoval}>Annuler</button>
          {:else}
            <button type="button" disabled={busy} aria-label={'Supprimer ' + entry.name} data-select-removal
              onclick={() => confirmRemoval(entry.name)}>Supprimer</button>
          {/if}
        </li>
      {/each}
    </ul>
  {:else if entries}<p>Aucun espace enregistré.</p>{/if}
  {#if error}<p class="notice" role="alert">{error}</p>{/if}
  <p role="status">{status}</p>
</details>

<style>
  .world-workspaces { margin-block: 1rem; }
  .world-workspaces summary { cursor: pointer; color: var(--accent); }
  .workspace-form { display: flex; flex-wrap: wrap; align-items: flex-end; gap: .5rem; }
  .workspace-startup { margin-block-start: .8rem; }
  .workspace-form div { display: grid; gap: .25rem; }
  .workspace-list { padding: 0; list-style: none; }
  .workspace-list li { display: flex; flex-wrap: wrap; align-items: center; gap: .5rem; padding-block: .5rem; border-block-end: 1px solid var(--border); }
  .workspace-list li div { flex: 1 1 12rem; }
  .workspace-list p { margin: .15rem 0 0; }
</style>
