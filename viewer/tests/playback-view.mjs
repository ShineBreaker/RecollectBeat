import assert from 'node:assert/strict';
import { errorText, formatClock, formatTime } from '../www/playback-view.mjs';

assert.equal(formatTime(-0.125), '-00:00.125');
assert.equal(formatTime(65.432), '01:05.432');
assert.equal(formatClock(-0.125), '-0:00.13');
assert.equal(formatClock(65.432), '1:05.43');
assert.equal(errorText(new Error('first line\nsecond line')), 'first line');
assert.equal(errorText('plain'), 'plain');

console.log('viewer playback view tests passed');
