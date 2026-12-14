// One scope per view. Callers pass only display options, never search text or player data.
const key = scope => 'wfhelper-rust:display:' + scope;

export function readView(scope) {
  try {
    const saved = JSON.parse(localStorage.getItem(key(scope)));
    if (saved && typeof saved === 'object' && !Array.isArray(saved)) return saved;
  } catch { /* Unavailable storage or corrupted preferences. */ }
  return {};
}

export function saveView(scope, options) {
  try { localStorage.setItem(key(scope), JSON.stringify(options)); }
  catch { /* The current session keeps its selection. */ }
}

export function choice(value, options, fallback = options[0]) {
  return options.includes(value) ? value : fallback;
}
