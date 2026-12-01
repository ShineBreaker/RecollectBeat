import assert from 'node:assert/strict';
import { VisualSettingsView, objectScaleFromSteps } from '../www/visual-settings-view.mjs';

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

function button(fx) {
  const value = control();
  value.dataset = { fx };
  value.classList = {
    values: new Set(),
    toggle(name, enabled) {
      if (enabled) this.values.add(name);
      else this.values.delete(name);
    },
  };
  return value;
}

const objectSize = control();
objectSize.value = '-2';
const objectSizeValue = { textContent: '' };
const standard = button('standard');
const classic = button('classic');
const controls = { objectSize, objectSizeValue };
const viewerCalls = [];
const view = new VisualSettingsView({
  controls,
  getViewer: () => ({
    setObjectScale: (scale) => viewerCalls.push(['scale', scale]),
    setMultiFxClassic: (enabled) => viewerCalls.push(['fx', enabled]),
  }),
  documentRef: {
    querySelectorAll() {
      return [standard, classic];
    },
  },
});

assert.deepEqual(objectScaleFromSteps(-4), { steps: -3, scale: 0.7 });
assert.deepEqual(objectScaleFromSteps(2), { steps: 1, scale: 1.1 });
assert.deepEqual(objectScaleFromSteps('bad'), { steps: 0, scale: 1 });

view.bind();
objectSize.dispatch('input');
assert.equal(objectSizeValue.textContent, '-2');
assert.deepEqual(viewerCalls, [['scale', 0.8]]);

classic.dispatch('click');
assert.equal(standard.classList.values.has('on'), false);
assert.equal(classic.classList.values.has('on'), true);
assert.deepEqual(viewerCalls.at(-1), ['fx', true]);

standard.dispatch('click');
assert.equal(standard.classList.values.has('on'), true);
assert.equal(classic.classList.values.has('on'), false);
assert.deepEqual(viewerCalls.at(-1), ['fx', false]);

console.log('viewer visual settings view tests passed');
