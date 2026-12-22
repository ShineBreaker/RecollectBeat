import assert from 'node:assert/strict';
import { bindPlayfieldInput } from '../www/playfield-input.mjs';

globalThis.window = new EventTarget();
globalThis.document = new EventTarget();
const canvas = new EventTarget();
const captured = new Set();
let measurements = 0;
Object.assign(canvas, {
  width: 400,
  height: 600,
  getBoundingClientRect() {
    measurements += 1;
    return { left: 10, top: 20, width: 200, height: 300 };
  },
  hasPointerCapture: id => captured.has(id),
  setPointerCapture: id => captured.add(id),
  releasePointerCapture: id => captured.delete(id),
});
const queue = [];
const recording = [];
let presses = 0;
const reset = bindPlayfieldInput(canvas, {
  pointer(...args) {
    if (args[2] < 0) return false;
    queue.push(args);
    return true;
  },
  clearInput: () => { queue.length = 0; },
}, stamp => stamp / 1000, () => { presses += 1; }, item => recording.push(item));

function dispatch(type, pointerId, clientX, samples) {
  const event = Object.assign(new Event(type), { button: 0, buttons: 1, pointerId, clientX, clientY: 30 });
  if (samples) event.getCoalescedEvents = () => samples.map(([position, timeStamp]) => ({
    pointerId, clientX: position, clientY: 30, timeStamp,
  }));
  canvas.dispatchEvent(event);
}

dispatch('pointerdown', 1, 12);
dispatch('pointerdown', 2, 16);
assert.equal(presses, 2, 'every accepted press flushes judgement immediately');
canvas.dispatchEvent(Object.assign(new Event('pointerdown'), {
  button: 2, buttons: 1, pointerId: 9, clientX: 12, clientY: 30,
}));
assert.equal(presses, 2, 'a non-primary press does not flush');
const before = measurements;
dispatch('pointermove', 1, 45, [[20, 10], [30, 28], [45, 53]]);
assert.deepEqual(recording.slice(0, 5).map(({ id, kind, x, y }) => ({ id, kind, x, y })), [
  { id: 1, kind: 'down', x: 0.01, y: 1 / 30 },
  { id: 2, kind: 'down', x: 0.03, y: 1 / 30 },
  { id: 1, kind: 'move', x: 0.05, y: 1 / 30 },
  { id: 1, kind: 'move', x: 0.1, y: 1 / 30 },
  { id: 1, kind: 'move', x: 0.175, y: 1 / 30 },
]);
assert.equal(recording.slice(0, 5).every(input => Number.isFinite(input.time)), true);
assert.equal(measurements - before, 1);
assert.deepEqual(queue.slice(2), [
  [1, 'move', 20, 20, 0.01],
  [1, 'move', 40, 20, 0.028],
  [1, 'move', 70, 20, 0.053],
]);
dispatch('pointermove', 2, 18, []);
dispatch('pointermove', 2, 19);
dispatch('pointerup', 1, 45);
assert.deepEqual(queue.slice(-3).map(row => row.slice(0, 4)), [
  [2, 'move', 16, 20], [2, 'move', 18, 20], [1, 'up', 70, 20],
]);
dispatch('pointermove', 2, 45, [[24, 70], [5, 80], [45, 90]]);
assert.deepEqual(queue.at(-1), [2, 'up', 28, 20, 0.08]);
assert.equal(captured.size, 0);
dispatch('pointerdown', 3, 12);
reset();
assert.equal(captured.size, 0);
assert.equal(queue.length, 0);
console.log('viewer playfield input tests passed');
