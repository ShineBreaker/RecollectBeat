import assert from 'node:assert/strict';
import { PlaybackControlsView } from '../www/playback-controls-view.mjs';

function control() {
  return {
    listeners: {},
    addEventListener(type, listener) {
      this.listeners[type] = listener;
    },
    dispatch(type, event = {}) {
      this.listeners[type]?.(event);
    },
  };
}

const controls = {
  playPause: control(),
  restart: control(),
  stop: control(),
  abLoop: control(),
  speed: control(),
  timelineWrap: control(),
  decide: control(),
  runToEnd: control(),
};
controls.speed.value = '2';
controls.timelineWrap.setPointerCapture = () => {
  controls.timelineWrap.captured = true;
};
controls.timelineWrap.releasePointerCapture = () => {
  controls.timelineWrap.released = true;
};

const state = { loaded: false, playing: false, first: -0.1 };
const events = [];
const timeline = {
  timeAt() {
    return 3.25;
  },
  updateTip() {
    events.push('tip');
  },
  hideTip() {
    events.push('hide-tip');
  },
};
const view = new PlaybackControlsView({
  controls,
  timeline,
  getState: () => ({ ...state }),
  onOpenChart: () => events.push('open'),
  onPlay: () => {
    state.playing = true;
    events.push('play');
  },
  onPause: () => {
    state.playing = false;
    events.push('pause');
  },
  onSeek: (time) => events.push(['seek', time]),
  onSetSpeed: (speed) => events.push(['speed', speed]),
  onCycleAb: () => events.push('ab'),
  onDecide: () => events.push('decide'),
  onRunToEnd: () => events.push('run'),
});

view.bind();
controls.playPause.dispatch('click');
assert.deepEqual(events, ['open']);

state.loaded = true;
controls.playPause.dispatch('click');
controls.playPause.dispatch('click');
controls.restart.dispatch('click');
controls.stop.dispatch('click');
controls.speed.dispatch('change');
controls.abLoop.dispatch('click');
controls.decide.dispatch('click');
controls.runToEnd.dispatch('click');
assert.deepEqual(events, [
  'open',
  'play',
  'pause',
  ['seek', -0.1],
  'pause',
  ['seek', -0.1],
  ['speed', '2'],
  'ab',
  'decide',
  'run',
]);

state.playing = true;
const down = {
  pointerId: 4,
  prevented: false,
  preventDefault() {
    this.prevented = true;
  },
};
controls.timelineWrap.dispatch('pointerdown', down);
assert.equal(down.prevented, true);
assert.equal(controls.timelineWrap.captured, true);
assert.equal(view.isDragging(), true);
controls.timelineWrap.dispatch('pointermove', {});
controls.timelineWrap.dispatch('pointerup', { pointerId: 4 });
assert.equal(view.isDragging(), false);
assert.equal(controls.timelineWrap.released, true);
assert.equal(state.playing, true);
assert.deepEqual(events.slice(-6), ['pause', ['seek', 3.25], 'tip', ['seek', 3.25], 'tip', 'play']);

controls.timelineWrap.dispatch('pointercancel');
assert.deepEqual(events.at(-1), 'hide-tip');

view.syncSpeed(1.5);
assert.equal(controls.speed.value, '1.5');

console.log('viewer playback controls view tests passed');
