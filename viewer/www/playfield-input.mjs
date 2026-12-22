// Pointer capture keeps each touch paired with its release across the canvas edge.
// `onPress` lets the page advance judgement immediately on pointerdown; drawing can stay on
// the animation-frame clock while the local attack sound does not wait for it.
export function bindPlayfieldInput(canvas, viewer, chartTime, onPress = null, onInput = null) {
  const active = new Map();
  function sample(event, kind, rect) {
    const time = chartTime(event.timeStamp);
    if (time == null) return false;
    rect ??= canvas.getBoundingClientRect();
    const pixelX = (event.clientX - rect.left) * canvas.width / rect.width;
    const pixelY = (event.clientY - rect.top) * canvas.height / rect.height;
    if (!viewer.pointer(event.pointerId, kind, pixelX, pixelY, time)) return false;
    onInput?.({ id: event.pointerId, kind, x: pixelX / canvas.width, y: pixelY / canvas.height, time });
    const point = active.get(event.pointerId);
    if (point) {
      point[0] = pixelX;
      point[1] = pixelY;
    } else {
      active.set(event.pointerId, [pixelX, pixelY]);
    }
    return true;
  }
  function finish(event) {
    const id = event.pointerId;
    if (!active.has(id)) return;
    const time = chartTime(event.timeStamp);
    if (time != null && viewer.pointer(id, 'up', ...active.get(id), time)) {
      const [x, y] = active.get(id);
      onInput?.({ id, kind: 'up', x: x / canvas.width, y: y / canvas.height, time });
    }
    active.delete(id);
    if (canvas.hasPointerCapture(id)) canvas.releasePointerCapture(id);
  }
  canvas.addEventListener('pointerdown', event => {
    if (event.button !== 0 || !sample(event, 'down')) return;
    canvas.setPointerCapture(event.pointerId);
    onPress?.();
  });
  canvas.addEventListener('pointermove', event => {
    if (!active.has(event.pointerId)) return;
    if (!(event.buttons & 1)) return finish(event);
    const samples = event.getCoalescedEvents?.();
    if (!samples?.length) {
      if (!sample(event, 'move')) finish(event);
      return;
    }
    const rect = canvas.getBoundingClientRect();
    for (const move of samples) {
      if (!sample(move, 'move', rect)) {
        finish(move);
        break;
      }
    }
  });
  for (const type of ['pointerup', 'pointercancel', 'lostpointercapture']) {
    canvas.addEventListener(type, finish);
  }
  function reset() {
    const time = chartTime(performance.now());
    viewer.clearInput();
    for (const id of active.keys()) {
      if (time != null) {
        const [x, y] = active.get(id);
        onInput?.({ id, kind: 'up', x: x / canvas.width, y: y / canvas.height, time });
      }
      if (canvas.hasPointerCapture(id)) canvas.releasePointerCapture(id);
    }
    active.clear();
  }
  window.addEventListener('blur', reset);
  document.addEventListener('visibilitychange', () => { if (document.hidden) reset(); });
  return reset;
}
