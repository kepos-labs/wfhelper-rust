export const DASHBOARD_WIDGETS = {
  cycles: 'Cycles',
  fissures: 'Fissures',
  foundry: 'Fabrications prêtes',
  marketAlerts: 'Alertes du Marché',
  masteryGoals: 'Objectifs de Maîtrise',
  baro: 'Baro Ki’Teer',
  inventoryValue: 'Valeur du stock',
  trades: 'Résumé des échanges',
  mission: 'Dernière mission',
  arbitration: 'Arbitrages récents',
  goals: 'Objectifs de fabrication',
};

const ids = Object.keys(DASHBOARD_WIDGETS);
const history = ['trades', 'mission', 'arbitration'];
export const DASHBOARD_PRESETS = [
  { id: 'daily', label: 'Quotidien', order: ids, hidden: ['goals'] },
  {
    id: 'relics', label: 'Reliques', order: ['fissures'],
    hidden: ['foundry', 'goals', 'masteryGoals', 'inventoryValue', 'marketAlerts', ...history],
  },
  {
    id: 'foundry', label: 'Fabrication', order: ['foundry', 'goals', 'masteryGoals'],
    hidden: ['fissures', 'marketAlerts', ...history],
  },
];

export const dashboardSpans = id => id === 'arbitration' ? [2, 'full'] : [1, 2, 'full'];

function knownIds(value) {
  return Array.isArray(value) ? [...new Set(value.filter(id => ids.includes(id)))] : [];
}

function normalizeDashboardLayout(layout) {
  const hidden = layout == null ? ['goals'] : knownIds(layout.hidden);
  const spans = Object.fromEntries(ids.map(id => {
    const span = layout?.spans?.[id];
    return [id, dashboardSpans(id).includes(span) ? span : id === 'arbitration' ? 'full' : 1];
  }));
  return {
    order: [...new Set([...knownIds(layout?.order), ...ids])],
    hidden: hidden.length < ids.length ? hidden : [],
    spans,
    columns: Object.fromEntries(ids.flatMap(id => {
      const column = layout?.columns?.[id];
      return spans[id] === 1 && (column === 0 || column === 1) ? [[id, column]] : [];
    })),
  };
}

export function normalizeDashboardLayouts(raw) {
  const legacy = Array.isArray(raw?.order) && Array.isArray(raw.hidden) ? raw : null;
  return { narrow: normalizeDashboardLayout(legacy ?? raw?.narrow), wide: normalizeDashboardLayout(legacy ?? raw?.wide) };
}

export function dashboardLayoutForPreset(id) {
  return normalizeDashboardLayout(DASHBOARD_PRESETS.find(preset => preset.id === id));
}

export function updateDashboardLayout(layout, id, action) {
  const index = layout.order.indexOf(id);
  if (index < 0) return layout;

  if (action === 'toggle') {
    const hidden = layout.hidden.includes(id) ? layout.hidden.filter(item => item !== id) : [...layout.hidden, id];
    return hidden.length < layout.order.length ? { ...layout, hidden } : layout;
  }
  if (dashboardSpans(id).includes(action)) {
    const columns = { ...layout.columns };
    if (action !== 1) delete columns[id];
    return { ...layout, columns, spans: { ...layout.spans, [id]: action } };
  }
  if (layout.spans[id] === 1 && ['auto', 'left', 'right'].includes(action)) {
    const columns = { ...layout.columns };
    if (action === 'auto') delete columns[id];
    else columns[id] = action === 'left' ? 0 : 1;
    return { ...layout, columns };
  }
  const offset = action === 'up' ? -1 : action === 'down' ? 1 : 0;
  const target = index + offset;
  if (!offset || target < 0 || target >= layout.order.length) return layout;
  const order = layout.order.slice();
  [order[index], order[target]] = [order[target], order[index]];
  return { ...layout, order };
}

// In the large layout a wide widget ends the current run. Unassigned widgets
// follow their nearest assigned predecessor, or the first assignment if leading.
export function planDashboardColumns(layout) {
  const groups = [];
  let run = [];
  function flush() {
    if (!run.length) return;
    const columns = [[], []];
    let column = run.map(id => layout.columns[id]).find(value => value !== undefined);
    const split = Math.ceil(run.length / 2);
    run.forEach((id, index) => {
      if (layout.columns[id] !== undefined) column = layout.columns[id];
      columns[column ?? (index < split ? 0 : 1)].push(id);
    });
    groups.push({ id: run[0], columns });
    run = [];
  }
  for (const id of layout.order) {
    if (layout.hidden.includes(id)) continue;
    if (layout.spans[id] === 1) run.push(id);
    else {
      flush();
      groups.push({ id, full: true });
    }
  }
  flush();
  return groups;
}
