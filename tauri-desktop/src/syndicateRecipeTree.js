const maximum = (a, b) => a > b ? a : b;

export function filterRecipeTree(root, { hideBlueprints, hideCompleted }, isTreeRoot = true) {
  function visit(node, isRoot = false) {
    if (hideBlueprints && !isRoot && node.is_blueprint) return null;
    const retained = hideBlueprints ? node.children.filter(child => !child.is_blueprint) : node.children;
    const children = retained.map((child) => visit(child)).filter(Boolean);
    if (hideCompleted && children.length === 0 && BigInt(node.missing) === 0n
      && (!isRoot || retained.length === 0)) return null;
    return { ...node, children, childrenHidden: children.length < node.children.length };
  }
  return visit(root, isTreeRoot);
}

export function filterExpandedRecipeChildren(children, filters) {
  return children.map(child => filterRecipeTree(child, filters, false)).filter(Boolean);
}

export function summarizeRecipeTree(root) {
  const blueprints = new Map();
  const materials = new Map();
  let credits = 0n;
  let costKnown = true;
  let timeKnown = true;

  function visit(node) {
    const needed = BigInt(node.needed);
    let seconds = 0n;
    if (node.truncated) {
      costKnown = false;
      timeKnown = false;
      return { min: 0n, max: 0n };
    }
    if (node.output != null) {
      const output = BigInt(node.output);
      const builds = maximum(1n, (needed + output - 1n) / output);
      if (node.credits == null) costKnown = false;
      else credits += BigInt(node.credits) * builds;
      if (node.seconds == null) timeKnown = false;
      else seconds = BigInt(node.seconds) * builds;
    } else if (node.children.length === 0) {
      const map = node.is_blueprint ? blueprints : materials;
      const existing = map.get(node.id);
      const owned = BigInt(node.owned);
      map.set(node.id, {
        id: node.id, name: node.name, owned: existing ? maximum(existing.owned, owned) : owned,
        needed: node.reusable ? maximum(existing?.needed ?? 0n, needed) : (existing?.needed ?? 0n) + needed,
      });
    }

    let longest = 0n;
    let sequential = 0n;
    for (const child of node.children) {
      const time = visit(child);
      longest = maximum(longest, time.min);
      sequential += time.min;
    }
    return { min: seconds + longest, max: seconds + sequential };
  }

  const time = visit(root);
  const missing = (entries) => [...entries.values()]
    .map(item => ({ ...item, missing: item.needed - item.owned }))
    .filter(item => item.missing > 0n);
  return {
    credits: costKnown ? credits : null,
    minSeconds: timeKnown ? time.min : null,
    maxSeconds: timeKnown ? time.max : null,
    blueprints: missing(blueprints),
    materials: missing(materials),
  };
}
