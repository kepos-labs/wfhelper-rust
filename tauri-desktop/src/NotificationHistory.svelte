<script>
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';

  const seenKey = 'wfhelper-rust:notifications-seen-at';
  const dateFormat = new Intl.DateTimeFormat('fr-FR', { dateStyle: 'short', timeStyle: 'short' });
  let dialog = $state();
  let rows = $state.raw([]);
  let seen = $state(readSeen());
  let error = $state('');
  let busy = $state(false);
  let request = 0;
  let refreshAfterEdit = false;
  let unread = $derived(rows.filter((row) => Date.parse(row.at) > seen).length);

  function readSeen() {
    try { return Number(localStorage.getItem(seenKey)) || 0; }
    catch { return 0; }
  }

  function markSeen() {
    seen = Math.max(seen, Date.now(), ...rows.map((row) => Date.parse(row.at)));
    try { localStorage.setItem(seenKey, String(seen)); } catch {}
  }

  async function load(action = { type: 'list' }) {
    const current = ++request;
    try {
      const updated = await invoke('notification_history', { action });
      if (current !== request) return;
      rows = Array.isArray(updated) ? updated : [];
      error = '';
      if (dialog?.open) markSeen();
    } catch (reason) {
      if (current === request) error = String(reason);
    }
  }

  async function edit(action) {
    if (busy) return;
    busy = true;
    try { await load(action); }
    finally {
      busy = false;
      if (refreshAfterEdit) {
        refreshAfterEdit = false;
        void load();
      }
    }
  }

  function open() {
    dialog.showModal();
    dialog.querySelector('form button')?.focus();
    markSeen();
    void load();
  }

  onMount(() => {
    let closed = false;
    let stop;
    listen('notification-history-changed', () => {
      if (busy) refreshAfterEdit = true;
      else void load();
    })
      .then((unsubscribe) => {
        if (closed) unsubscribe();
        else { stop = unsubscribe; void load(); }
      }).catch(() => { if (!closed) void load(); });
    return () => { closed = true; request += 1; stop?.(); };
  });
</script>

<button type="button" class="notification-bell" aria-label="Historique des notifications"
  title="Historique des notifications" onclick={open}>
  <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
    <path d="M18 8a6 6 0 1 0-12 0c0 7-3 9-3 9h18s-3-2-3-9" />
    <path d="M13.7 21a2 2 0 0 1-3.4 0" />
  </svg>
  {#if unread}<span class="bell-count">{unread}</span>{/if}
</button>

<dialog bind:this={dialog} aria-labelledby="notification-history-title">
  <header>
    <h1 id="notification-history-title">Historique des notifications</h1>
    <div class="history-actions">
      <button type="button" disabled={busy || !rows.length}
        onclick={() => edit({ type: 'clear' })}>Tout effacer</button>
      <form method="dialog"><button aria-label="Fermer" title="Fermer">×</button></form>
    </div>
  </header>
  {#if error}
    <p class="notice" role="alert">{error}</p>
  {/if}
  {#if rows.length}
    <ul>
      {#each rows as row (row.id)}
        <li data-kind={row.kind}>
          <div class="notification-text">
            <div class="notification-heading">
              <strong>{row.title}</strong>
              <time datetime={row.at}>{dateFormat.format(new Date(row.at))}</time>
            </div>
            <p>{row.body}</p>
          </div>
          <button type="button" disabled={busy} aria-label={'Retirer ' + row.title}
            onclick={() => edit({ type: 'remove', id: row.id })}>×</button>
        </li>
      {/each}
    </ul>
  {:else if !error}
    <p class="empty">Aucune notification</p>
  {/if}
</dialog>

<style>
  .notification-bell { display: inline-flex; gap: .28rem; align-items: center; padding: .15rem .3rem; background: none; border-color: transparent; color: var(--muted); line-height: 1; }
  .notification-bell:hover { color: var(--accent); }
  .notification-bell svg { width: .96rem; height: .96rem; }
  .bell-count { color: var(--accent); font-variant-numeric: tabular-nums; }
  dialog { box-sizing: border-box; inline-size: min(36rem, calc(100vw - 2rem)); max-block-size: min(35rem, calc(100dvh - 2rem)); padding: 1rem; border: 1px solid var(--border); border-radius: .65rem; background: var(--panel); color: light-dark(#232937, #e8e4dc); font: 1rem/1.4 Barlow, 'Segoe UI', sans-serif; }
  dialog:modal { overscroll-behavior: contain; }
  dialog::backdrop { background: rgb(0 0 0 / 55%); overflow: hidden; overscroll-behavior: contain; }
  header, .history-actions { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: .4rem; }
  header { margin-block-end: .7rem; }
  dialog header h1 { margin: 0; font: 700 1.25rem/1.2 var(--electron-display, 'Segoe UI', sans-serif); }
  button { cursor: pointer; }
  ul { display: grid; gap: .25rem; padding: 0; margin: 0; list-style: none; }
  li { display: grid; grid-template-columns: auto minmax(0, 1fr) auto; align-items: start; gap: .55rem; padding: .4rem .55rem; border: 1px solid var(--border); border-radius: .4rem; }
  li::before { content: ''; margin-block-start: .45rem; width: .5rem; height: .5rem; background: var(--muted); border-radius: 50%; }
  li[data-kind=world]::before { background: var(--accent); }
  li[data-kind=trade]::before { background: var(--success); }
  li[data-kind=message]::before { background: var(--electron-blue, var(--accent)); }
  .notification-heading { display: flex; flex-wrap: wrap; justify-content: space-between; column-gap: .4rem; }
  time, li p, .empty { color: var(--muted); font-size: var(--type-small); }
  li p { margin: 0; }
  .notification-text { overflow-wrap: anywhere; }
  .empty { padding: .8rem 0; text-align: center; }
</style>
