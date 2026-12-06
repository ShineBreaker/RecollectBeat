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
const hitStyleLower = control();
const hitStyleUpper = control();
const backgroundStyle = control();
backgroundStyle.value = '0';
const frameStyle = control();
frameStyle.value = '0';
const controls = { objectSize, objectSizeValue, backgroundStyle, frameStyle, hitStyleLower, hitStyleUpper };
const viewerCalls = [];
const view = new VisualSettingsView({
  controls,
  getViewer: () => ({
    setObjectScale: (scale) => viewerCalls.push(['scale', scale]),
    setMultiFxClassic: (enabled) => viewerCalls.push(['fx', enabled]),
    setHitStyles: (lower, upper) => viewerCalls.push(['hits', lower, upper]),
    setBackgroundStyle: (style) => viewerCalls.push(['background', style]),
    setFrameStyle: (style) => viewerCalls.push(['frame', style]),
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
assert.deepEqual(viewerCalls.at(-1), ['hits', false, false]);
backgroundStyle.value = '2';
backgroundStyle.dispatch('change');
assert.deepEqual(viewerCalls.at(-1), ['background', 2]);
frameStyle.value = '5';
frameStyle.dispatch('change');
assert.deepEqual(viewerCalls.at(-1), ['frame', 5]);
objectSize.dispatch('input');
assert.equal(objectSizeValue.textContent, '-2');
assert.deepEqual(viewerCalls.at(-1), ['scale', 0.8]);

hitStyleLower.value = '1';
hitStyleLower.dispatch('change');
assert.deepEqual(viewerCalls.at(-1), ['hits', true, false]);
hitStyleUpper.value = '1';
hitStyleUpper.dispatch('change');
assert.deepEqual(viewerCalls.at(-1), ['hits', true, true]);
hitStyleLower.value = '0';
hitStyleLower.dispatch('change');
assert.deepEqual(viewerCalls.at(-1), ['hits', false, true]);

classic.dispatch('click');
assert.equal(standard.classList.values.has('on'), false);
assert.equal(classic.classList.values.has('on'), true);
assert.deepEqual(viewerCalls.at(-1), ['fx', true]);

standard.dispatch('click');
assert.equal(standard.classList.values.has('on'), true);
assert.equal(classic.classList.values.has('on'), false);
assert.deepEqual(viewerCalls.at(-1), ['fx', false]);

console.log('viewer visual settings view tests passed');
