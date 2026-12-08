import assert from 'node:assert/strict';
import {
  DEFAULT_MODE,
  controlsFromSnapshot,
  normalizeGauge,
  normalizeHiSpeed,
  normalizeMode,
  parseMode,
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
  assert.equal(parseMode('game'), 'game');
  assert.equal(parseMode('unknown'), null);
  assert.equal(normalizeHiSpeed(''), 1);
  assert.equal(normalizeHiSpeed('2.5'), 2.5);
  assert.equal(normalizeHiSpeed('-1'), -1);
  assert.equal(normalizeGauge('hard'), 'hard');
  assert.equal(normalizeGauge('clearp'), 'standard');
  assert.equal(normalizeGauge(undefined), 'standard');
}

function controls() {
  assert.deepEqual(
    readOptions({ seed: '0x12', side: '1', opponent: 1, mode: 'game', hiSpeed: '2' }),
    { seed: 18, side: 1, opponent: true, mode: 'game', hiSpeed: 2, gauge: 'standard' },
  );
  assert.equal(readOptions({ seed: '1', side: '0', opponent: false, mode: 'invalid', hiSpeed: '1' }).mode, 'invalid');
  assert.deepEqual(
    controlsFromSnapshot({
      seed_hex: '0x00000012',
      player_side: 1,
      show_opponent: true,
      mode: 'preview',
      hi_speed: 2,
      gauge: 'hard',
    }),
    {
      seed: '0x00000012',
      side: '1',
      opponent: true,
      mode: 'preview',
      hiSpeed: '2',
      gauge: 'hard',
    },
  );
}

seeds();
modesAndSpeed();
controls();
console.log('viewer options tests passed');
