// Native dismissal sends a cancellable event so nested panels can close first.
export function dialogBackdrop(element) {
  if ('closedBy' in element) {
    element.closedBy = 'any';
    return;
  }
  let pressOutside = false;
  function isBackdrop(event) {
    if (event.target !== element) return false;
    const { left, right, top, bottom } = element.getBoundingClientRect();
    return event.clientX < left || event.clientX > right || event.clientY < top || event.clientY > bottom;
  }
  function pointerDown(event) {
    pressOutside = event.isPrimary && event.button === 0 && isBackdrop(event);
  }
  function click(event) {
    const dismiss = pressOutside && isBackdrop(event);
    pressOutside = false;
    if (dismiss && element.dispatchEvent(new Event('cancel', { cancelable: true }))) element.close();
  }
  element.addEventListener('pointerdown', pointerDown);
  element.addEventListener('click', click);
  return {
    destroy() {
      element.removeEventListener('pointerdown', pointerDown);
      element.removeEventListener('click', click);
    },
  };
}
