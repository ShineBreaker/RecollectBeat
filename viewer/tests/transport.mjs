import assert from 'node:assert/strict';
import { advanceClock, resolveBoundary } from '../www/transport.mjs';

function clocks() {
  assert.deepEqual(
    advanceClock({ time: 1, lastNow: 1000, now: 1100, speed: 2 }),
    { time: 1.2, lastNow: 1100 },
  );
  assert.deepEqual(
    advanceClock({ time: 1, lastNow: 1000, now: 2000, speed: 2 }),
    { time: 1.5, lastNow: 2000 },
  );
  assert.deepEqual(
    advanceClock({ time: 1, lastNow: 1000, now: 1100, speed: 2, audioTime: 1.125 }),
    { time: 1.125, lastNow: 1000 },
  );
}

function boundaries() {
  assert.deepEqual(
    resolveBoundary({ time: 2.1, first: 0, end: 5, loop: { a: 1, b: 2 } }),
    { time: 1, action: 'loop' },
  );
  assert.deepEqual(
    resolveBoundary({ time: 5.1, first: 0, end: 5, loop: { a: null, b: null } }),
    { time: 5, action: 'stop' },
  );
  assert.deepEqual(
    resolveBoundary({ time: -0.5, first: 0, end: 5, loop: { a: null, b: null } }),
    { time: 0, action: 'clamp' },
  );
  assert.deepEqual(
    resolveBoundary({ time: 1.5, first: 0, end: 5, loop: { a: null, b: null } }),
    { time: 1.5, action: 'continue' },
  );
}

clocks();
boundaries();
console.log('viewer transport tests passed');
