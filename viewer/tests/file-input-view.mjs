import assert from 'node:assert/strict';
import { FileInputView } from '../www/file-input-view.mjs';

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

const openChart = control();
const chartFile = control();
chartFile.files = [];
chartFile.click = () => {
  chartFile.clicked = true;
};
const dragOverlay = {
  hidden: true,
  classList: {
    remove(name) {
      if (name === 'hidden') dragOverlay.hidden = false;
    },
    add(name) {
      if (name === 'hidden') dragOverlay.hidden = true;
    },
  },
};
const windowRef = {
  listeners: {},
  addEventListener(type, listener) {
    this.listeners[type] = listener;
  },
  dispatch(type, event = {}) {
    this.listeners[type]?.(event);
  },
};
const selected = [];
const view = new FileInputView({
  controls: { openChart, chartFile, dragOverlay },
  onChartFile: (file) => selected.push(['chart', file.name]),
  onAudioFile: (file) => selected.push(['audio', file.name]),
  windowRef,
});

view.bind();
openChart.dispatch('click');
assert.equal(chartFile.clicked, true);

const enter = {
  dataTransfer: { types: ['Files'] },
  preventDefault() {
    this.prevented = true;
  },
};
windowRef.dispatch('dragenter', enter);
assert.equal(enter.prevented, true);
assert.equal(dragOverlay.hidden, false);

windowRef.dispatch('drop', {
  dataTransfer: {
    files: [
      { name: 'chart.json', type: 'application/json' },
      { name: 'music.ogg', type: 'audio/ogg' },
    ],
  },
  preventDefault() {},
});
assert.deepEqual(selected, [
  ['audio', 'music.ogg'],
  ['chart', 'chart.json'],
]);
assert.equal(dragOverlay.hidden, true);

console.log('viewer file input view tests passed');
