<script>
  import { invoke } from '@tauri-apps/api/core';

  let pending = false;
  let linkError = $state(false);

  async function open(key) {
    if (pending) return;
    pending = true;
    linkError = false;
    try {
      await invoke('about_open_link', { key });
    } catch {
      linkError = true;
    } finally {
      pending = false;
    }
  }
</script>

<div class="community-footer" role="group" aria-label="Communauté">
  <button
    class="feedback"
    type="button"
    data-feedback-open
    title="Retours sur WFHelper Rust"
    aria-label="Retours sur WFHelper Rust"
    onclick={() => open('feedback')}
  >
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" aria-hidden="true">
      <path d="M21 15a3 3 0 01-3 3H8l-5 4V6a3 3 0 013-3h12a3 3 0 013 3z" />
      <path d="M8 10h8M8 14h5" />
    </svg>
    <span>Retours</span>
  </button>
  <div class="community-row">
    <button
      class="discord"
      type="button"
      data-community-link="discord"
      title="Rejoindre le Discord"
      aria-label="Rejoindre le Discord"
      onclick={() => open('discord')}
    >
      <svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
        <path d="M20.317 4.37a19.79 19.79 0 0 0-4.885-1.515.074.074 0 0 0-.079.037c-.21.375-.444.865-.608 1.25a18.27 18.27 0 0 0-5.487 0 12.64 12.64 0 0 0-.617-1.25.077.077 0 0 0-.079-.037A19.736 19.736 0 0 0 3.677 4.37a.07.07 0 0 0-.032.027C.533 9.046-.32 13.58.099 18.058a.082.082 0 0 0 .031.056 19.9 19.9 0 0 0 5.993 3.03.078.078 0 0 0 .084-.028c.462-.63.874-1.295 1.226-1.994a.076.076 0 0 0-.041-.106 13.1 13.1 0 0 1-1.872-.892.077.077 0 0 1-.008-.128c.126-.094.252-.192.372-.291a.074.074 0 0 1 .078-.011c3.928 1.793 8.18 1.793 12.061 0a.074.074 0 0 1 .079.01c.12.099.246.198.373.292a.077.077 0 0 1-.007.128c-.598.349-1.22.65-1.873.891a.077.077 0 0 0-.04.107c.36.698.772 1.362 1.225 1.993a.076.076 0 0 0 .084.029 19.839 19.839 0 0 0 6.002-3.03.077.077 0 0 0 .032-.055c.5-5.177-.838-9.674-3.549-13.66a.061.061 0 0 0-.031-.029ZM8.02 15.331c-1.182 0-2.157-1.085-2.157-2.419 0-1.333.956-2.419 2.157-2.419 1.211 0 2.176 1.095 2.157 2.42 0 1.333-.956 2.418-2.157 2.418Zm7.975 0c-1.183 0-2.157-1.085-2.157-2.419 0-1.333.955-2.419 2.157-2.419 1.21 0 2.176 1.095 2.156 2.42 0 1.333-.946 2.418-2.156 2.418Z" />
      </svg>
    </button>
    <button
      class="patreon"
      type="button"
      data-community-link="patreon"
      title="Soutenir sur Patreon"
      aria-label="Soutenir sur Patreon"
      onclick={() => open('patreon')}
    >
      <svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
        <path d="M22.957 7.21c-.004-3.064-2.391-5.576-5.191-6.482-3.478-1.125-8.064-.962-11.384.604C2.357 3.231 1.093 7.391 1.046 11.54c-.039 3.411.302 12.396 5.369 12.46 3.765.047 4.326-4.804 6.068-7.133 1.24-1.656 2.836-2.126 4.801-2.612 3.376-.836 5.678-3.501 5.673-7.046Z" />
      </svg>
    </button>
  </div>
  {#if linkError}
    <p class="link-error" role="status">Impossible d’ouvrir ce lien.</p>
  {/if}
</div>

<style>
  .community-footer {
    display: grid;
    flex: none;
    gap: .5rem;
    margin-block-start: .5rem;
    color: var(--sidebar-text, var(--muted));
  }
  .community-footer button {
    display: flex;
    align-items: center;
    border: 0;
    border-radius: .42rem;
    background: transparent;
    color: inherit;
    cursor: pointer;
    text-align: start;
  }
  .feedback {
    gap: .75rem;
    min-block-size: 2.75rem;
    padding: .625rem .875rem;
    letter-spacing: .025em;
  }
  .feedback:hover {
    background: var(--sidebar-hover, var(--control));
    color: light-dark(#232937, #e8e4dc);
  }
  .feedback > svg { flex: none; inline-size: 1.5rem; block-size: 1.5rem; }
  .feedback > span { min-inline-size: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .community-row {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: .375rem;
    padding-inline: .5rem;
  }
  .community-row button { justify-content: center; padding: .5rem 0; }
  .community-row svg { flex: none; inline-size: 1.15rem; block-size: 1.15rem; }
  .discord:hover {
    background: color-mix(in oklab, var(--sidebar-active, var(--accent)) 16%, transparent);
    color: var(--sidebar-active, var(--accent));
  }
  .patreon:hover {
    background: color-mix(in oklab, var(--electron-danger, #f87171) 16%, transparent);
    color: var(--electron-danger, #f87171);
  }
  .link-error { margin: 0; color: var(--warning); font: var(--type-small)/1.35 "Barlow", sans-serif; }
  :global(.compact-sidebar) .community-row { grid-template-columns: minmax(0, 1fr); }
  :global(.compact-sidebar) .feedback { justify-content: center; padding-inline: .25rem; }
  :global(.compact-sidebar) .feedback > span { display: none; }
  @media (max-width: 800px) {
    .community-row { grid-template-columns: minmax(0, 1fr); }
    .feedback { justify-content: center; padding-inline: .25rem; }
    .feedback > span { display: none; }
  }
</style>
