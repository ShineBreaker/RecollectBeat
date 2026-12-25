import assert from 'node:assert/strict';
import { t } from '../www/i18n.mjs';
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
const backgroundStyleHint = { textContent: '', hidden: true };
const frameStyleHint = { textContent: '', hidden: true };
const judgeAreaOverlay = control();
judgeAreaOverlay.checked = false;
const controls = {
  objectSize, objectSizeValue, backgroundStyle, frameStyle, hitStyleLower, hitStyleUpper,
  backgroundStyleHint, frameStyleHint, judgeAreaOverlay,
};
const viewerCalls = [];
const view = new VisualSettingsView({
  controls,
  getViewer: () => ({
    setObjectScale: (scale) => viewerCalls.push(['scale', scale]),
    setMultiFxClassic: (enabled) => viewerCalls.push(['fx', enabled]),
    setHitStyles: (lower, upper) => viewerCalls.push(['hits', lower, upper]),
    setBackgroundStyle: (style) => viewerCalls.push(['background', style]),
    setFrameStyle: (style) => viewerCalls.push(['frame', style]),
    setJudgeAreaOverlay: (enabled) => viewerCalls.push(['judge', enabled]),
  }),
  documentRef: {
    querySelectorAll() {
      return [standard, classic];
    },
  },
});

assert.deepEqual(objectScaleFromSteps(-4), { steps: -3, scale: 4 / 3 - 0.3 });
assert.deepEqual(objectScaleFromSteps(2), { steps: 2, scale: 4 / 3 + 0.2 });
assert.deepEqual(objectScaleFromSteps(5), { steps: 2, scale: 4 / 3 + 0.2 });
assert.deepEqual(objectScaleFromSteps('bad'), { steps: 0, scale: 4 / 3 });

view.bind();
assert.deepEqual(viewerCalls[0], ['scale', 4 / 3 - 0.2]);
assert.deepEqual(viewerCalls.at(-1), ['hits', false, false]);
backgroundStyle.value = '2';
backgroundStyle.dispatch('change');
assert.deepEqual(viewerCalls.at(-1), ['background', 2]);
frameStyle.value = '5';
frameStyle.dispatch('change');
assert.deepEqual(viewerCalls.at(-1), ['frame', 5]);

// Stage styles are offered only when their animation archive is present; the
// plain default (-1) always is, and missing styles hide behind a hint instead.
view.syncAnimStyles(['gmbg_02', 'gmframe_05', 'music', 'gmbg_02']);
assert.equal(backgroundStyle.value, '2');
assert.equal(frameStyle.value, '5');
assert.match(backgroundStyle.innerHTML, /默认/);
assert.match(backgroundStyle.innerHTML, /样式 3/);
assert.doesNotMatch(backgroundStyle.innerHTML, /样式 2/);
assert.match(frameStyle.innerHTML, /无/);
assert.match(frameStyle.innerHTML, /样式 6/);
assert.equal(backgroundStyleHint.hidden, true);
assert.equal(frameStyleHint.hidden, true);
assert.deepEqual(viewerCalls.at(-1), ['frame', 5]);

view.syncAnimStyles([]);
assert.equal(backgroundStyle.value, '-1');
assert.equal(frameStyle.value, '-1');
assert.equal(backgroundStyleHint.hidden, false);
assert.equal(frameStyleHint.hidden, false);
assert.equal(backgroundStyleHint.textContent, t('settings.background_hint'));
assert.equal(frameStyleHint.textContent, t('settings.frame_hint'));
assert.deepEqual(viewerCalls.at(-1), ['frame', -1]);

// The judgement-area overlay is opt-in and starts off.
judgeAreaOverlay.checked = true;
judgeAreaOverlay.dispatch('change');
assert.deepEqual(viewerCalls.at(-1), ['judge', true]);
judgeAreaOverlay.checked = false;
judgeAreaOverlay.dispatch('change');
assert.deepEqual(viewerCalls.at(-1), ['judge', false]);
objectSize.dispatch('input');
assert.equal(objectSizeValue.textContent, '-2');
assert.deepEqual(viewerCalls.at(-1), ['scale', 4 / 3 - 0.2]);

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
