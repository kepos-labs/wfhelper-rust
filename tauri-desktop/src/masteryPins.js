export const masteryPinKey = 'wfhelper.mastery.pins';
const maxPins = 200;

function validIds(values) {
  const rows = Array.isArray(values) ? values : [];
  return [...new Set(rows.filter(id => typeof id === 'string' && id.length > 0 && id.length <= 500))]
    .slice(0, maxPins);
}

export function decodeMasteryPins(raw) {
  const saved = JSON.parse(raw ?? '[]');
  const ids = validIds(Array.isArray(saved) ? saved : saved?.ids);
  const keep = validIds(saved?.keep).filter(id => ids.includes(id));
  return { ids, keep };
}

export function toggleMasteryPin(saved, id, mastered) {
  if (saved.ids.includes(id)) {
    return { ids: saved.ids.filter(value => value !== id), keep: saved.keep.filter(value => value !== id) };
  }
  if (saved.ids.length >= maxPins) return null;
  return { ids: [...saved.ids, id], keep: mastered ? [...saved.keep, id] : saved.keep };
}

export function masteredPins(saved, rows, observed) {
  if (!observed || !saved.ids.length) return [];
  const confirmed = new Map(rows.filter(row => row.mastered === true).map(row => [row.id, row]));
  return saved.ids.filter(id => confirmed.has(id) && !saved.keep.includes(id)).map(id => confirmed.get(id));
}

export function restoreMasteryPins(saved, completed) {
  const room = Math.max(0, maxPins - saved.ids.length);
  const restore = validIds(completed).filter(id => !saved.ids.includes(id)).slice(0, room);
  return { ids: [...saved.ids, ...restore], keep: [...saved.keep, ...restore] };
}
