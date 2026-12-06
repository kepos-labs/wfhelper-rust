<script>
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';

  let { onComplete, onCancel } = $props();
  const windows = navigator.userAgent.includes('Windows');
  let dialog;
  let busy = $state('');
  let error = $state('');
  const progress = {
    automatic: 'Activation du suivi de l’inventaire…',
    json: 'Sélection et lecture de l’inventaire…',
    aleca: 'Sélection et lecture du cache AlecaFrame…',
    skip: 'Enregistrement du choix…',
    helper: 'Ouverture de la page des versions…',
  };

  onMount(() => {
    const element = dialog;
    element.showModal();
    return () => {
      if (element.open) element.close();
    };
  });

  function cancel(event) {
    event?.preventDefault();
    if (!busy && onCancel) {
      dialog.close();
      onCancel();
    }
  }

  async function choose(action) {
    if (busy) return;
    busy = action;
    error = '';
    try {
      if (action === 'helper') {
        await invoke('about_open_link', { key: 'helper' });
        return;
      }
      if (action === 'skip') {
        await onComplete(await invoke('set_inventory_disabled', { disabled: true }));
        return;
      }
      const picker = action === 'json' ? 'pick_inventory_file'
        : action === 'aleca' ? 'pick_aleca_inventory_file' : null;
      const path = picker ? await invoke(picker) : null;
      if (picker && !path) return;
      const source = await invoke('change_inventory_source', { path });
      if (picker && source?.state !== 'ready') {
        throw new Error(action === 'aleca' ? 'Ce cache AlecaFrame n’a pas pu être chargé.'
          : 'Cet instantané n’a pas pu être chargé.');
      }
      await onComplete(source);
    } catch (reason) {
      error = reason instanceof Error ? reason.message : String(reason);
    } finally { busy = ''; }
  }
</script>

<dialog bind:this={dialog} oncancel={cancel} aria-labelledby="inventory-setup-title">
  <header>
    <div>
      <h1 id="inventory-setup-title">Configurer l’inventaire</h1>
      <p>Warframe ne fournit pas d’API locale d’inventaire. Choisis comment charger ton stock dans WFHelper Rust.</p>
    </div>
  </header>

  <div class="setup-sources">
    {#if windows}
      <section class="setup-source" aria-labelledby="setup-helper-title">
        <h2 id="setup-helper-title">warframe-api-helper</h2>
        <p>WFHelper Rust suit le fichier <code>inventory.json</code> généré par le helper de Sainan pendant que tu joues. Le helper est un programme séparé qui lit la mémoire du jeu. Le lien ci-dessous ouvre sa page de téléchargement.</p>
        <div class="setup-actions">
          <button type="button" class="setup-primary" disabled={Boolean(busy)} onclick={() => choose('automatic')}>Suivre l’instantané</button>
          <button type="button" disabled={Boolean(busy)} onclick={() => choose('helper')}>Versions officielles du helper</button>
        </div>
      </section>
    {/if}
    <section class="setup-source" aria-labelledby="setup-json-title">
      <h2 id="setup-json-title">Importer un JSON</h2>
      <p>Charge un fichier d’inventaire déjà disponible sur cet appareil. Cet import lit uniquement le fichier choisi.</p>
      <button type="button" class:setup-primary={!windows} disabled={Boolean(busy)} onclick={() => choose('json')}>Choisir un fichier JSON…</button>
    </section>
    <section class="setup-source" aria-labelledby="setup-aleca-title">
      <h2 id="setup-aleca-title">Importer le cache AlecaFrame</h2>
      <p>Choisis le fichier local <code>lastData.dat</code> créé par AlecaFrame. WFHelper Rust suit les mises à jour de ce fichier.</p>
      <button type="button" disabled={Boolean(busy)} onclick={() => choose('aleca')}>Choisir le cache AlecaFrame…</button>
    </section>
  </div>

  {#if !windows}<p>La collecte directe depuis Warframe sous Linux reste indisponible.</p>{/if}
  <p>Sans inventaire, tu peux consulter le Monde et les offres publiques du Marché. Les quantités possédées et les calculs basés sur ton stock dans Reliques, Fonderie et Maîtrise nécessitent un inventaire. Tu peux le connecter plus tard dans Réglages.</p>
  {#if windows}<p>Les overlays Windows de cette version utilisent les données publiques ou une capture d’écran, sans lire la mémoire du jeu.</p>{/if}
  <p role="status">{progress[busy] ?? ''}</p>
  {#if error}<p class="notice" role="alert">{error}</p>{/if}

  <footer class="setup-actions">
    <button type="button" disabled={Boolean(busy)} onclick={() => choose('skip')}>Continuer sans inventaire</button>
    {#if onCancel}<button type="button" disabled={Boolean(busy)} onclick={cancel}>Annuler</button>{/if}
  </footer>
</dialog>

<style>
  dialog {
    inline-size: min(45rem, calc(100% - 2rem));
    max-block-size: calc(100% - 2rem);
    padding: clamp(1rem, 3vw, 1.7rem);
    overflow: auto;
    color: inherit;
    background: var(--panel);
    border: 1px solid var(--border);
    border-radius: 10px;
  }
  dialog:modal { overscroll-behavior: contain; }
  dialog::backdrop { background: rgb(0 0 0 / 55%); overflow: hidden; overscroll-behavior: contain; }
  .setup-sources { display: grid; gap: .65rem; margin-block: 1rem .75rem; }
  .setup-source { padding: .8rem 1rem; border: 1px solid var(--border); border-radius: 8px; }
  .setup-source > button, .setup-source .setup-actions { margin-block-start: .55rem; }
  .setup-actions { display: flex; flex-wrap: wrap; gap: .5rem; }
  .setup-primary { background: var(--selected); color: var(--selected-text); border-color: var(--accent); }
  footer { margin-block-start: .85rem; padding-block-start: .85rem; border-block-start: 1px solid var(--border); }
  [role="status"]:empty { margin: 0; }
</style>
