import assert from 'node:assert/strict';
import { advanceClock, resolveBoundary } from '../www/transport.mjs';
import { TempoMap } from '../www/mods.mjs';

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
    { time: 1.125, lastNow: 1100 },
  );
  const songEnd = advanceClock({ time: 10, lastNow: 100, now: 10100, speed: 1, audioTime: 10.5 });
  assert.equal(advanceClock({ ...songEnd, now: 10116, speed: 1 }).time, 10.516);
  const ramped = advanceClock({
    time: 0,
    lastNow: 1000,
    now: 1100,
    speed: 1,
    tempo: TempoMap.constant(0.75),
  });
  assert.ok(Math.abs(ramped.time - 0.075) < 1e-12);
  assert.equal(ramped.lastNow, 1100);
  const ramp = advanceClock({
    time: 0,
    lastNow: 1000,
    now: 1100,
    speed: 2,
    tempo: TempoMap.linearRamp(1, 1.5, 1),
  });
  assert.ok(Math.abs(ramp.time - TempoMap.linearRamp(1, 1.5, 1).chartAtRealFrom(0, 0.2)) < 1e-12);
  const scratch = { time: 0, lastNow: 0 };
  const first = advanceClock({ time: 1, lastNow: 1000, now: 1016, speed: 1 }, scratch);
  assert.equal(first, scratch);
  assert.deepEqual(first, { time: 1.016, lastNow: 1016 });
  const second = advanceClock({ time: 1.016, lastNow: 1016, now: 1032, speed: 2 }, scratch);
  assert.equal(second, scratch);
  assert.deepEqual(second, { time: 1.048, lastNow: 1032 });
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
  const scratch = { time: 0, action: '' };
  const stop = resolveBoundary({ time: 6, first: 0, end: 5, loop: {} }, scratch);
  assert.equal(stop, scratch);
  assert.deepEqual(stop, { time: 5, action: 'stop' });
  const loop = resolveBoundary({ time: 3, first: 0, end: 5, loop: { a: 1, b: 2 } }, scratch);
  assert.equal(loop, scratch);
  assert.deepEqual(loop, { time: 1, action: 'loop' });
}

clocks();
boundaries();
console.log('viewer transport tests passed');
