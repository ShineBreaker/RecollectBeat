// Pointer capture keeps each touch paired with its release across the canvas edge.
export function bindPlayfieldInput(canvas, viewer, chartTime) {
  const active = new Map();
  function sample(event, kind) {
    const time = chartTime(event.timeStamp);
    if (time == null) return false;
    const rect = canvas.getBoundingClientRect();
    const point = [(event.clientX - rect.left) * canvas.width / rect.width,
      (event.clientY - rect.top) * canvas.height / rect.height];
    if (!viewer.pointer(event.pointerId, kind, ...point, time)) return false;
    active.set(event.pointerId, point);
    return true;
  }
  function finish(event) {
    const id = event.pointerId;
    if (!active.has(id)) return;
    const time = chartTime(event.timeStamp);
    if (time != null) viewer.pointer(id, 'up', ...active.get(id), time);
    active.delete(id);
    if (canvas.hasPointerCapture(id)) canvas.releasePointerCapture(id);
  }
  canvas.addEventListener('pointerdown', event => {
    if (event.button !== 0 || !sample(event, 'down')) return;
    canvas.setPointerCapture(event.pointerId);
  });
  canvas.addEventListener('pointermove', event => {
    if (!active.has(event.pointerId)) return;
    if (!(event.buttons & 1) || !sample(event, 'move')) finish(event);
  });
  for (const type of ['pointerup', 'pointercancel', 'lostpointercapture']) {
    canvas.addEventListener(type, finish);
  }
  function reset() {
    viewer.clearInput();
    for (const id of active.keys()) {
      if (canvas.hasPointerCapture(id)) canvas.releasePointerCapture(id);
    }
    active.clear();
  }
  window.addEventListener('blur', reset);
  document.addEventListener('visibilitychange', () => { if (document.hidden) reset(); });
  return reset;
}
