import assert from 'node:assert/strict';
import { cycleLoop, normalizeLoop } from '../www/loop.mjs';

function cycle() {
  assert.deepEqual(cycleLoop({ a: null, b: null }, 1.25), {
    loop: { a: 1.25, b: null },
    action: 'set-a',
  });
  assert.deepEqual(cycleLoop({ a: 1.25, b: null }, 1.27), {
    loop: { a: 1.27, b: null },
    action: 'update-a',
  });
  assert.deepEqual(cycleLoop({ a: 1.25, b: null }, 2), {
    loop: { a: 1.25, b: 2 },
    action: 'set-b',
  });
  assert.deepEqual(cycleLoop({ a: 1.25, b: 2 }, 2), {
    loop: { a: null, b: null },
    action: 'clear',
  });
}

function normalize() {
  assert.deepEqual(normalizeLoop(4, 1, 0, 5), { a: 1, b: 4 });
  assert.deepEqual(normalizeLoop(2, 2.005, 0, 5), { a: 2, b: 2.01 });
  assert.deepEqual(normalizeLoop(null, 2, 0, 5), { a: null, b: null });
  assert.deepEqual(normalizeLoop(-1, 8, 0, 5), { a: 0, b: 5 });
}

cycle();
normalize();
console.log('viewer loop tests passed');
