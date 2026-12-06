export function recipeNodeAt(root, branches, path) {
  if (!path || root.id !== path[0]) return null;
  let node = root;
  for (let index = 1; index < path.length; index++) {
    const branch = branches[JSON.stringify(path.slice(0, index))];
    if (branch?.open && branch.product !== node.id && path[index] === branch.product) index++;
    node = node.children.find(child => child.id === path[index])
      ?? (branch?.open ? branch.children?.find(child => child.id === path[index]) : null);
    if (!node) return null;
  }
  return node;
}

async function replayBranches(root, previous, load) {
  const branches = {};
  const paths = Object.keys(previous).filter(key => previous[key].children)
    .map(key => JSON.parse(key)).sort((left, right) => left.length - right.length);
  for (const path of paths) {
    const node = recipeNodeAt(root, branches, path);
    if (!node || node.children.length || !node.recipe_product_id || BigInt(node.missing) === 0n) continue;
    const recipe = await load(node.id, node.missing);
    if (!recipe?.root.children.length || path.slice(0, -1).includes(recipe.root.id)) continue;
    branches[JSON.stringify(path)] = {
      product: recipe.root.id, open: previous[JSON.stringify(path)].open,
      children: recipe.root.children.map(child => ({ ...child, children: [] })),
    };
  }
  return branches;
}

export async function replaySacrificeRecipe(previous, rootQuantity, load) {
  const jobs = new Map();
  function loadOnce(id, quantity) {
    const key = JSON.stringify([id, quantity]);
    if (!jobs.has(key)) jobs.set(key, load(id, quantity));
    return jobs.get(key);
  }
  const replayed = [];
  let quantity = rootQuantity;
  for (const [index, frame] of previous.entries()) {
    if (index > 0) {
      const parent = replayed.at(-1);
      const transition = parent.transition;
      if (transition?.nodePath) {
        const node = recipeNodeAt(parent.tree.root, parent.branches, transition.nodePath);
        const amount = node?.[transition.quantityField];
        if (!node || node.id !== frame.request.id || amount == null || BigInt(amount) === 0n) break;
        quantity = amount;
      } else {
        if (!parent.tree.used_for?.some(consumer => consumer.id === frame.request.id)) break;
        quantity = null;
      }
    }
    const tree = await loadOnce(frame.request.id, quantity);
    if (!tree) break;
    const branches = await replayBranches(tree.root, frame.branches, loadOnce);
    replayed.push({ ...frame, tree, branches, quantity });
  }
  return replayed;
}
