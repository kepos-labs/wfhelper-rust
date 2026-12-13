<script>
  import { invoke } from '@tauri-apps/api/core';

  let { compact = false } = $props();
  let checking = $state(false);
  let opening = $state(false);
  let message = $state('');
  let error = $state('');
  let releaseVersion = $state(null);

  async function check() {
    if (checking) return;
    checking = true;
    error = '';
    releaseVersion = null;
    message = '';
    try {
      const { installed, status, release } = await invoke('about_check_update');
      if (status === 'available' && release?.version) {
        releaseVersion = release.version;
        const label = release.prerelease ? 'Préversion' : 'Version';
        message = label + ' ' + release.version + ' disponible.';
      } else {
        message = {
          current: 'Aucune version plus récente pour cette plateforme. Version installée ' + installed + '.',
          noCompatibleRelease: 'Aucun paquet publié pour cette plateforme.',
          unsupportedPlatform: 'La vérification n’est pas disponible pour cette plateforme.',
        }[status] ?? 'Résultat de vérification indisponible.';
      }
    } catch (reason) { error = String(reason); }
    finally { checking = false; }
  }

  async function openRelease() {
    if (!releaseVersion || opening) return;
    opening = true;
    error = '';
    try { await invoke('about_open_release', { version: releaseVersion }); }
    catch (reason) { error = String(reason); }
    finally { opening = false; }
  }
</script>

<div class="update-check" class:compact>
  <button type="button" disabled={checking} onclick={check}>
    {checking ? 'Vérification…' : 'Vérifier les mises à jour'}
  </button>
  {#if releaseVersion}
    <button type="button" disabled={opening} onclick={openRelease}>Ouvrir cette version sur GitHub</button>
  {/if}
  <span class="update-message" role="status">{message}</span>
  {#if error}<span class="notice update-message" role="alert">{error}</span>{/if}
</div>

<style>
  .update-check { display: flex; flex-wrap: wrap; align-items: center; gap: .35rem; }
  .compact { flex-wrap: nowrap; position: relative; }
  .compact button { padding: .07rem .55rem; border-radius: 999px; font-size: var(--type-small); white-space: nowrap; }
  .compact .update-message:not(:empty) { position: absolute; inset: auto 0 calc(100% + .4rem) auto; inline-size: max-content; max-inline-size: min(22rem, 76vw); padding: .45rem .65rem; border-radius: .4rem; border: 1px solid var(--border); background: var(--panel); }
</style>
