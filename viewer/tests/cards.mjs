import assert from 'node:assert/strict';
import { availableDiffs, displayedDiff } from '../www/cards.mjs';

const song = {
  id: 'song',
  charts: {
    h: { level: 10 },
    w: { level: 12 },
  },
};

assert.deepEqual(availableDiffs(song), ['h', 'w']);
assert.deepEqual(availableDiffs({ charts: { x: { level: null } } }), ['x']);
assert.equal(displayedDiff(song, { id: 'song', diff: 'w' }, null), 'w');
assert.equal(displayedDiff(song, null, { id: 'song', diff: 'h' }), 'h');
assert.equal(displayedDiff(song, { id: 'other', diff: 'w' }, null), 'h');

console.log('viewer cards tests passed');
