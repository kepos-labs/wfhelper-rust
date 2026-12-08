import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';

export default defineConfig({
  plugins: [svelte()],
  resolve: { dedupe: ['svelte'] },
  // The shared grid is compiled without installing Electron's root dependencies.
  esbuild: { tsconfigRaw: '{}' },
});
