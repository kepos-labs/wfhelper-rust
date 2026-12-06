<script>
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import World from './World.svelte';

  let { panel } = $props();
  let data = $state.raw(null);
  let busy = $state(false);
  let error = $state('');
  let mounted = false;

  async function refresh() {
    if (busy || panel.id === 'arbitrations') return;
    busy = true;
    try {
      const snapshot = await invoke('world_snapshot');
      if (mounted) {
        data = snapshot;
        error = '';
      }
    } catch (reason) {
      if (mounted) error = String(reason);
    } finally { busy = false; }
  }

  onMount(() => {
    mounted = true;
    refresh();
    const timer = panel.id === 'arbitrations' ? null : setInterval(refresh, 60_000);
    return () => { mounted = false; clearInterval(timer); };
  });
</script>

<main class="detached">
  <World {data} {busy} {error} {refresh} tab={panel.tab} detached={panel} />
</main>

<style>
  .detached { max-inline-size: 80rem; margin-inline: auto; padding: 1.1rem; }
</style>
