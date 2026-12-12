// Uses WFHelper v2.1.1's spawn matcher, its CC BY-SA Codex data and the
// pinned warframe-public-export-plus region/dictionary data in the root lock.
import { createRequire } from 'node:module';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { writeFileSync } from 'node:fs';

const root = fileURLToPath(new URL('../../../', import.meta.url));
const deps = resolve(process.argv[2] ?? root, 'package.json');
const require = createRequire(deps);
const { build } = createRequire(require.resolve('vite'))('esbuild');
const result = await build({
  stdin: { contents: `
    import { getSpawnNodes } from './services/spawnNodes';
    import { setGameLocale } from './services/gameLocale';
    import { findEnemyByPartialName } from './src/lib/enemies/enemyInfo';
    import { CODEX_SCAN_REQUIREMENTS } from './src/data/codexScanRequirements';
    import { spawnNodesFor } from './src/lib/enemies/spawnNodes';
    setGameLocale('fr');
    const nodes = getSpawnNodes();
    const indices = new Map(nodes.map((node, index) => [node.nodeId, index]));
    const enemies = Object.fromEntries(Object.values(CODEX_SCAN_REQUIREMENTS).flatMap(entry => {
      const enemy = findEnemyByPartialName(entry.name);
      if (enemy?.name !== entry.name) return [];
      const ids = spawnNodesFor(enemy, nodes).map(node => indices.get(node.nodeId));
      return ids.length ? [[entry.name.trim().toLowerCase(), ids]] : [];
    }));
    module.exports = {
      nodes: nodes.map(({ nodeId: id, node, planet, mission, minLevel, maxLevel, darkSector, tileSet }) =>
        ({ id, node, planet, mission, minLevel, maxLevel, darkSector, tileSet })),
      enemies,
    };
  `, resolveDir: root },
  bundle: true, platform: 'node', format: 'cjs', packages: 'external', write: false,
  tsconfigRaw: {},
  plugins: [{
    name: 'no-electron-logging',
    setup(plugin) {
      plugin.onResolve({ filter: /^\.\/logger$/ }, () => ({ path: 'logger', namespace: 'silent' }));
      plugin.onLoad({ filter: /.*/, namespace: 'silent' }, () => ({
        contents: 'exports.withScope = () => ({ warn() {}, info() {} });',
      }));
    },
  }],
});

const output = { exports: {} };
new Function('require', '__dirname', 'module', result.outputFiles[0].text)(require, dirname(deps), output);
const { nodes, enemies } = output.exports;
writeFileSync(new URL('./wiki-spawns.json', import.meta.url), JSON.stringify({ nodes, enemies }) + '\n');
console.log(`${nodes.length} nodes, ${Object.keys(enemies).length} enemies`);
