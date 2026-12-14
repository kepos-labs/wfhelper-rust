// A historical slug can group several sales. A conflicting identifier must
// invalidate the whole group, even when another sale repeats the first ID.
export function tradeLinks(sold, references, keyFor) {
  const result = new Map();
  for (const item of sold) {
    const key = keyFor(item);
    if (!key) continue;
    const direct = item.internalName?.startsWith('/Lotus/') ? item.internalName : null;
    const cached = item.wfmSlug && Object.hasOwn(references, item.wfmSlug) ? references[item.wfmSlug] : null;
    const id = direct ?? cached;
    if (!id) continue;
    const conflict = (direct && cached && direct !== cached) || (result.has(key) && result.get(key) !== id);
    result.set(key, conflict ? null : id);
  }
  return result;
}
