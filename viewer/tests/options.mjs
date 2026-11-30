import assert from 'node:assert/strict';
import {
  DEFAULT_MODE,
  controlsFromSnapshot,
  normalizeHiSpeed,
  normalizeMode,
  parseSeed,
  readOptions,
} from '../www/options.mjs';

function seeds() {
  assert.equal(parseSeed('0x6b04d9dc'), 0x6b04d9dc);
  assert.equal(parseSeed('123'), 123);
  assert.equal(parseSeed('0Xff'), 255);
  assert.equal(parseSeed(''), 0);
  assert.throws(() => parseSeed('-1'), /种子必须是/);
  assert.throws(() => parseSeed('0x100000000'), /种子必须是/);
}

function modesAndSpeed() {
  assert.equal(normalizeMode('preview'), 'preview');
  assert.equal(normalizeMode('unknown'), DEFAULT_MODE);
  assert.equal(normalizeHiSpeed(''), 1);
  assert.equal(normalizeHiSpeed('2.5'), 2.5);
  assert.equal(normalizeHiSpeed('-1'), -1);
}

function controls() {
  assert.deepEqual(
    readOptions({ seed: '0x12', side: '1', opponent: 1, mode: 'game', hiSpeed: '2' }),
    { seed: 18, side: 1, opponent: true, mode: 'game', hiSpeed: 2 },
  );
  assert.deepEqual(
    controlsFromSnapshot({
      seed_hex: '0x00000012',
      player_side: 1,
      show_opponent: true,
      mode: 'preview',
      hi_speed: 2,
    }),
    {
      seed: '0x00000012',
      side: '1',
      opponent: true,
      mode: 'preview',
      hiSpeed: '2',
    },
  );
}

seeds();
modesAndSpeed();
controls();
console.log('viewer options tests passed');
