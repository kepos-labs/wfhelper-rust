const key = 'wf_hide_foundry_claims';

export function excludeFoundryClaims() {
  try { return (localStorage.getItem(key) ?? '1') === '1'; }
  catch { return true; }
}

export function saveExcludeFoundryClaims(value) {
  try {
    localStorage.setItem(key, value ? '1' : '0');
    return true;
  } catch {
    return false;
  }
}
