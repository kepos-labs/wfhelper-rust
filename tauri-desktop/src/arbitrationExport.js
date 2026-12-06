export const MAX_ARBITRATION_EXPORT_SLOTS = 80;

export function arbitrationSlotKey(row) {
  return row.epochMs + ':' + row.nodeId;
}

export function selectedArbitrationSlots(rows, selection) {
  if (!selection.size) return [];
  const chosen = new Map();
  for (const row of rows) {
    const key = arbitrationSlotKey(row);
    if (selection.has(key) && !chosen.has(key)) chosen.set(key, row);
  }
  return [...chosen.values()].sort((a, b) => a.epochMs - b.epochMs || a.nodeId.localeCompare(b.nodeId));
}

export function arbitrationExportGroups(slots, timeZone) {
  const day = new Intl.DateTimeFormat('fr-FR', { timeZone, dateStyle: 'full' });
  const time = new Intl.DateTimeFormat('fr-FR', { timeZone, timeStyle: 'short' });
  const groups = new Map();
  for (const slot of slots) {
    const label = day.format(slot.epochMs);
    if (!groups.has(label)) groups.set(label, []);
    groups.get(label).push({ ...slot, time: time.format(slot.epochMs) });
  }
  return [...groups].map(([day, rows]) => ({ day, rows }));
}

export async function renderArbitrationPng(slots) {
  if (!slots.length || slots.length > MAX_ARBITRATION_EXPORT_SLOTS) {
    throw new Error('Choisis entre 1 et 80 créneaux.');
  }
  const zone = Intl.DateTimeFormat().resolvedOptions().timeZone;
  const groups = arbitrationExportGroups(slots, zone);
  const canvas = document.createElement('canvas');
  const width = 840;
  const height = 98 + groups.length * 38 + slots.length * 30 + 42;
  canvas.width = width * 2;
  canvas.height = height * 2;
  const context = canvas.getContext('2d');
  if (!context) throw new Error('Rendu de l’image indisponible.');
  context.scale(2, 2);
  context.fillStyle = '#101b26';
  context.fillRect(0, 0, width, height);
  context.fillStyle = '#e9f1fb';
  context.font = '600 30px "Segoe UI", sans-serif';
  context.fillText('Calendrier des arbitrages', 27, 47);
  context.fillStyle = '#b7c8db';
  context.font = '16px "Segoe UI", sans-serif';
  context.fillText(slots.length + ' créneau(x) · ' + (zone?.replaceAll('_', ' ') ?? 'Heure locale'), 28, 76);

  const columns = [
    { key: 'time', x: 28, width: 65 },
    { key: 'node', x: 104, width: 312 },
    { key: 'mission', x: 426, width: 192 },
    { key: 'faction', x: 629, width: 183 },
  ];
  let y = 98;
  for (const group of groups) {
    context.fillStyle = '#25394b';
    context.fillRect(18, y, width - 36, 29);
    context.fillStyle = '#b3e8ec';
    context.font = '600 16px "Segoe UI", sans-serif';
    context.fillText(group.day, 28, y + 20);
    context.font = '16px "Segoe UI", sans-serif';
    y += 38;
    for (const row of group.rows) {
      context.fillStyle = '#192837';
      context.fillRect(18, y, width - 36, 27);
      context.fillStyle = '#e9f1fb';
      for (const column of columns) {
        context.fillText(row[column.key] ?? '—', column.x, y + 19, column.width);
      }
      y += 30;
    }
  }
  context.fillStyle = '#b7c8db';
  context.font = '14px "Segoe UI", sans-serif';
  context.fillText('WFHelper Rust · Source du calendrier : Browse.wf', 28, height - 19);
  return new Promise((resolve, reject) => canvas.toBlob(
    blob => blob ? resolve(blob) : reject(new Error('Encodage PNG indisponible.')), 'image/png',
  ));
}
