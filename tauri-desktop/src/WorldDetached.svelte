<script>
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import World from './World.svelte';
  import WorldAlerts from './WorldAlerts.svelte';

  let { panel } = $props();
  let data = $state.raw(null);
  let busy = $state(false);
  let error = $state('');
  let mounted = false;
  let pinned = $state(false);
  let pinBusy = $state(false);
  let pinError = $state('');
  let linkError = $state('');

  async function openLink(destination, item) {
    linkError = '';
    try {
      await invoke('world_open_link', { destination, item: { id: item.id, name: item.name, bounty: item.bounty } });
    } catch (reason) {
      if (mounted) linkError = String(reason);
    }
  }

  async function readPin() {
    if (pinBusy) return;
    pinBusy = true;
    try {
      const current = await invoke('world_window_pin', { pinned: null });
      if (mounted) {
        pinned = current;
        pinError = '';
      }
    } catch {
      if (mounted) pinError = 'Épinglage du panneau indisponible.';
    } finally { if (mounted) pinBusy = false; }
  }

  async function setPin(next) {
    if (pinBusy) return;
    pinBusy = true;
    pinError = '';
    try {
      const current = await invoke('world_window_pin', { pinned: next });
      if (mounted) pinned = current;
    } catch {
      if (mounted) pinError = 'Impossible de modifier l’épinglage du panneau.';
    } finally { if (mounted) pinBusy = false; }
  }

  async function refresh() {
    if (busy) return;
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
    void readPin();
    const fetchesWorld = panel.id !== 'arbitrations' && panel.id !== 'fissure-alerts';
    if (fetchesWorld) refresh();
    const timer = fetchesWorld ? setInterval(refresh, 60_000) : null;
    return () => { mounted = false; clearInterval(timer); };
  });
</script>

<svelte:window onfocus={readPin} />

<main class="detached electron-appearance">
  <div class="detached-pin">
    <label for="detached-pin">Toujours au premier plan</label>
    <input id="detached-pin" type="checkbox" checked={pinned} disabled={pinBusy}
      onchange={(event) => {
        const next = event.currentTarget.checked;
        event.currentTarget.checked = pinned;
        void setPin(next);
      }}>
  </div>
  {#if pinError}<p class="notice" role="status">{pinError}</p>{/if}
  {#if linkError}<p class="notice" role="status">{linkError}</p>{/if}
  {#if panel.id === 'fissure-alerts'}
    <header><h1>{panel.name}</h1></header>
    <WorldAlerts controls standalone />
  {:else}
    <World {data} {busy} {error} {refresh} tab={panel.tab} detached={panel}
      onSources={panel.full || panel.id === 'baro' ? (item) => openLink('sources', item) : undefined}
      onEquipment={panel.full || panel.id === 'tracker' ? (item) => openLink('equipment', item) : undefined} />
  {/if}
</main>

<style>
  .detached { max-inline-size: 80rem; margin-inline: auto; padding: 1.1rem; }
  .detached-pin { display: flex; justify-content: flex-end; align-items: center; gap: .4rem; margin-block-end: .5rem; }
  .detached-pin input { accent-color: var(--accent); }
</style>
