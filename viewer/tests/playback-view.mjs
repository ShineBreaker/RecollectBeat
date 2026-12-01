import assert from 'node:assert/strict';
import { errorText, formatClock, formatTime } from '../www/playback-view.mjs';

assert.equal(formatTime(-0.125), '-00:00.125');
assert.equal(formatTime(65.432), '01:05.432');
assert.equal(formatClock(-0.125), '-0:00.13');
assert.equal(formatClock(65.432), '1:05.43');
assert.equal(errorText(new Error('first line\nsecond line')), 'first line');
assert.equal(errorText('plain'), 'plain');

const empty = {
  hidden: false,
  classList: {
    toggle(name, enabled) {
      if (name === 'hidden') empty.hidden = enabled;
    },
  },
};
function control() {
  return {
    disabled: false,
    textContent: '',
    classList: { toggle() {} },
    setAttribute() {},
  };
}
const elements = {
  empty,
  playPause: control(),
  restart: control(),
  stop: control(),
  abLoop: control(),
  timeLabel: control(),
  timelineStats: control(),
  hudFps: control(),
};
const { PlaybackView } = await import('../www/playback-view.mjs');
const view = new PlaybackView({ elements, diffNames: {} });
view.updateTransport({ loaded: true, playing: false, time: 0, end: 1, density: null, ab: { a: null, b: null } });
assert.equal(empty.hidden, true);
view.updateTransport({ loaded: false, playing: false, time: 0, end: 1, density: null, ab: { a: null, b: null } });
assert.equal(empty.hidden, false);
view.updateFps(59.6);
assert.equal(elements.hudFps.textContent, '60 fps');

console.log('viewer playback view tests passed');
