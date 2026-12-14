const key = 'wf_auto_focus_search';

export function searchFocusEnabled() {
  try { return localStorage.getItem(key) === '1'; }
  catch { return false; }
}

export function saveSearchFocus(value) {
  localStorage.setItem(key, value ? '1' : '0');
}

// Lazy views can mount after navigation. Stop as soon as the user interacts.
export function focusViewSearch(main) {
  let cancel;
  function update() {
    cancel?.();
    if (!searchFocusEnabled()) return;
    const previous = document.activeElement;
    const observer = new MutationObserver(tryFocus);
    const timeout = setTimeout(stop, 1500);
    function stop() {
      if (cancel === stop) cancel = undefined;
      observer.disconnect();
      clearTimeout(timeout);
      document.removeEventListener('pointerdown', stop, true);
      document.removeEventListener('keydown', stop, true);
    }
    function tryFocus() {
      if (document.activeElement !== previous || document.querySelector('dialog[open]')) return stop();
      const input = [...main.querySelectorAll('input[type=search]:enabled')].find(el => el.getClientRects().length);
      if (input) {
        stop();
        input.focus({ preventScroll: true });
      }
    }
    cancel = stop;
    document.addEventListener('pointerdown', stop, true);
    document.addEventListener('keydown', stop, true);
    observer.observe(main, { childList: true, subtree: true });
    queueMicrotask(() => { if (cancel === stop) tryFocus(); });
  }
  return { update, destroy() { cancel?.(); } };
}
