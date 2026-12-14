import { mount } from 'svelte';
import App from './App.svelte';
import './style.css';
import { initializeAppearance } from './appearanceSettings.js';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { detachedWorldPanel } from './worldDetached.js';

initializeAppearance();
const target = document.getElementById('app');
const label = window.__TAURI_INTERNALS__?.metadata?.currentWindow ? getCurrentWindow().label : null;
const panel = detachedWorldPanel(location.search, label);
if (panel) {
  import('./WorldDetached.svelte').then(({ default: WorldDetached }) => {
    mount(WorldDetached, { target, props: { panel } });
  }).catch(() => {
    target.setAttribute('role', 'alert');
    target.textContent = 'Impossible d’ouvrir le panneau Monde.';
  });
} else {
  mount(App, { target });
}
