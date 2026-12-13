<script>
  import { tick } from 'svelte';

  let { filters, children } = $props();
  let viewport;
  let content;
  let zoom = $state(1);
  let drag = $state.raw(null);
  let movement = $state('');
  const minimum = 0.15;
  const maximum = 3;
  const directions = {
    ArrowUp: [0, -56], ArrowDown: [0, 56], ArrowLeft: [-56, 0], ArrowRight: [56, 0],
  };
  const percentage = new Intl.NumberFormat('fr-FR', { style: 'percent', maximumFractionDigits: 0 });

  function resize(value, centerX, centerY) {
    const next = Math.max(minimum, Math.min(maximum, value));
    if (zoom === next) return;
    const ratio = next / zoom;
    const { scrollLeft, scrollTop } = viewport;
    zoom = next;
    tick().then(() => viewport?.scrollTo({
      left: (scrollLeft + centerX) * ratio - centerX,
      top: (scrollTop + centerY) * ratio - centerY,
    }));
  }

  function adjustZoom(factor) {
    resize(zoom * factor, viewport.clientWidth / 2, viewport.clientHeight / 2);
  }

  function wheelZoom(event) {
    if (!event.deltaY) return;
    event.preventDefault();
    const rect = viewport.getBoundingClientRect();
    resize(zoom * (event.deltaY < 0 ? 1.1 : 0.9), event.clientX - rect.left, event.clientY - rect.top);
  }

  function wheel(node) {
    node.addEventListener('wheel', wheelZoom, { passive: false });
    return { destroy: () => node.removeEventListener('wheel', wheelZoom) };
  }

  export async function fit() {
    // Measure the viewport at its natural size even after shrinking a tall branch.
    const previousZoom = zoom;
    zoom = 1;
    await tick();
    const width = content?.offsetWidth;
    const height = content?.offsetHeight;
    if (!width || !height || !viewport?.clientWidth || !viewport.clientHeight) {
      zoom = previousZoom;
      return;
    }
    zoom = Math.max(minimum, Math.min(1, viewport.clientWidth / width, viewport.clientHeight / height));
    await tick();
    viewport?.scrollTo(0, 0);
  }

  function startDrag(event) {
    if (event.button !== 0 || drag) return;
    if (event.currentTarget === viewport && (event.pointerType === 'touch'
      || event.target.closest('button, a, input, select, textarea, label, summary'))) return;
    event.currentTarget.focus();
    event.currentTarget.setPointerCapture(event.pointerId);
    drag = {
      pointer: event.pointerId, x: event.clientX, y: event.clientY,
      left: viewport.scrollLeft, top: viewport.scrollTop,
    };
  }

  function moveDrag(event) {
    if (drag?.pointer !== event.pointerId) return;
    viewport.scrollTo({ left: drag.left + drag.x - event.clientX, top: drag.top + drag.y - event.clientY });
  }

  function stopDrag(event) {
    if (drag?.pointer !== event.pointerId) return;
    if (drag.left !== viewport.scrollLeft || drag.top !== viewport.scrollTop) {
      movement = 'Vue de l’arbre déplacée.';
    }
    drag = null;
  }

  function keyPan(event) {
    const direction = directions[event.key];
    if (!direction) return;
    event.preventDefault();
    viewport.scrollBy(direction[0], direction[1]);
    movement = {
      ArrowUp: 'Défilement vers le haut.', ArrowDown: 'Défilement vers le bas.',
      ArrowLeft: 'Défilement vers la gauche.', ArrowRight: 'Défilement vers la droite.',
    }[event.key];
  }
</script>

<div class="tree-toolbar">
  {@render filters()}
  <div class="tree-controls">
    <button type="button" class="tree-grip" class:dragging={drag !== null}
      aria-label="Déplacer l’arbre avec les flèches ou en glissant"
      title="Utilise les flèches ou fais glisser cette poignée"
      onpointerdown={startDrag} onpointermove={moveDrag} onpointerup={stopDrag}
      onpointercancel={stopDrag} onlostpointercapture={stopDrag} onkeydown={keyPan}>Déplacer</button>
    <button type="button" aria-label="Réduire l’arbre" disabled={zoom <= minimum} onclick={() => adjustZoom(0.9)}>−</button>
    <button type="button" aria-label="Agrandir l’arbre" disabled={zoom >= maximum} onclick={() => adjustZoom(1.1)}>+</button>
    <button type="button" aria-label="Ajuster l’arbre à la vue" title="Ajuster l’arbre à la vue" onclick={fit}>↺</button>
    <output aria-label="Zoom de l’arbre">{percentage.format(zoom)}</output>
  </div>
</div>
<span class="visually-hidden" aria-live="polite">{movement}</span>
<!-- svelte-ignore a11y_no_noninteractive_tabindex (Scrollable tree uses native keyboard scrolling.) -->
<div class="tree-viewport" role="region" aria-label="Vue de l’arbre de fabrication"
  tabindex="0" bind:this={viewport} use:wheel class:dragging={drag !== null}
  onpointerdown={startDrag} onpointermove={moveDrag} onpointerup={stopDrag}
  onpointercancel={stopDrag} onlostpointercapture={stopDrag}>
  <div class="tree-content" bind:this={content} style:zoom>
    {@render children()}
  </div>
</div>

<style>
  .tree-toolbar {
    flex: none;
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: center;
    gap: .25rem .75rem;
    padding-block: .25rem;
  }
  .tree-controls { display: flex; align-items: center; margin-inline-start: auto; gap: .15rem; }
  .tree-controls button {
    min-block-size: 1.8rem;
    padding: .2rem .4rem;
    border-color: transparent;
    background: transparent;
    font: inherit;
    font-size: var(--type-small);
  }
  .tree-controls button:hover:not(:disabled) { background: var(--control); }
  output { min-inline-size: 3rem; font-size: var(--type-small); text-align: center; font-variant-numeric: tabular-nums; }
  .visually-hidden { position: absolute; inline-size: 1px; block-size: 1px; overflow: hidden; clip-path: inset(50%); }
  .tree-grip { cursor: grab; touch-action: none; -webkit-user-select: none; user-select: none; }
  .tree-viewport { cursor: grab; }
  .tree-grip.dragging, .tree-viewport.dragging { cursor: grabbing; }
  .tree-viewport.dragging { user-select: none; }
  .tree-viewport:focus-visible { outline: 2px solid CanvasText; outline-offset: -2px; }
  .tree-viewport { flex: 1; min-block-size: 0; overflow: auto; overscroll-behavior: contain;
    border: 1px solid var(--border); border-radius: .45rem; }
  .tree-content {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 1.5rem;
    inline-size: max-content;
    min-inline-size: 100%;
    padding: .8rem;
  }
</style>
