import assert from 'node:assert/strict';
import { t } from '../www/i18n.mjs';
import { VisualSettingsView, normalizePerspective, objectScaleFromSteps } from '../www/visual-settings-view.mjs';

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

assert.deepEqual(objectScaleFromSteps(-4), { steps: -3, scale: 0.7 });
assert.deepEqual(objectScaleFromSteps(2), { steps: 1, scale: 1.1 });
assert.deepEqual(objectScaleFromSteps('bad'), { steps: 0, scale: 1 });

view.bind();
assert.deepEqual(viewerCalls[0], ['scale', 0.8]);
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

// Perspective settings clamp to the shared PlayfieldPerspective ranges and fall back on non-finite input.
assert.deepEqual(normalizePerspective(), {
  enabled: false, tiltDeg: 45, laneCoverPercent: 0, sceneScale: 1,
});
assert.deepEqual(normalizePerspective({}), {
  enabled: false, tiltDeg: 45, laneCoverPercent: 0, sceneScale: 1,
});
assert.deepEqual(
  normalizePerspective({ enabled: true, tiltDeg: 30, laneCoverPercent: 25, sceneScale: 1.2 }),
  { enabled: true, tiltDeg: 30, laneCoverPercent: 25, sceneScale: 1.2 },
);
assert.deepEqual(
  normalizePerspective({ enabled: 1, tiltDeg: -10, laneCoverPercent: -5, sceneScale: 0.2 }),
  { enabled: true, tiltDeg: 0, laneCoverPercent: 0, sceneScale: 0.5 },
);
assert.deepEqual(
  normalizePerspective({ enabled: false, tiltDeg: 90, laneCoverPercent: 85, sceneScale: 2 }),
  { enabled: false, tiltDeg: 60, laneCoverPercent: 70, sceneScale: 1.25 },
);
assert.deepEqual(
  normalizePerspective({ tiltDeg: NaN, laneCoverPercent: 'bad', sceneScale: Infinity }),
  { enabled: false, tiltDeg: 45, laneCoverPercent: 0, sceneScale: 1 },
);

// Legacy stubs without the four optional perspective controls skip binding and applying cleanly.
assert.equal(view.applyPerspective(), null);
assert.deepEqual(view.setPerspective(true, 40, 10, 1.1), {
  enabled: true, tiltDeg: 40, laneCoverPercent: 10, sceneScale: 1.1,
});
assert.deepEqual(viewerCalls.at(-1), ['fx', false], 'skipped perspective controls do not emit viewer calls');

const tiltTrack = control();
tiltTrack.checked = false;
const trackTiltDeg = control();
trackTiltDeg.value = '45';
trackTiltDeg.disabled = false;
const trackTiltDegValue = { textContent: '' };
const laneCoverPercent = control();
laneCoverPercent.value = '0';
const laneCoverPercentValue = { textContent: '' };
const sceneScale = control();
sceneScale.value = '1.00';
const sceneScaleValue = { textContent: '' };
const perspectiveCalls = [];
const perspectiveView = new VisualSettingsView({
  controls: {
    ...controls,
    tiltTrack, trackTiltDeg, trackTiltDegValue,
    laneCoverPercent, laneCoverPercentValue,
    sceneScale, sceneScaleValue,
  },
  getViewer: () => ({
    setObjectScale: (scale) => viewerCalls.push(['scale', scale]),
    setMultiFxClassic: (enabled) => viewerCalls.push(['fx', enabled]),
    setHitStyles: (lower, upper) => viewerCalls.push(['hits', lower, upper]),
    setBackgroundStyle: (style) => viewerCalls.push(['background', style]),
    setFrameStyle: (style) => viewerCalls.push(['frame', style]),
    setJudgeAreaOverlay: (enabled) => viewerCalls.push(['judge', enabled]),
    setPerspective: (...args) => perspectiveCalls.push(args),
  }),
  documentRef: { querySelectorAll: () => [] },
});
perspectiveView.bind();

assert.equal(trackTiltDeg.disabled, true);
assert.equal(trackTiltDegValue.textContent, '45°');
assert.equal(laneCoverPercentValue.textContent, '0%');
assert.equal(sceneScaleValue.textContent, '1.00');
assert.deepEqual(perspectiveCalls[0], [false, 45, 0, 1]);

tiltTrack.checked = true;
tiltTrack.dispatch('change');
assert.equal(trackTiltDeg.disabled, false);
assert.deepEqual(perspectiveCalls.at(-1), [true, 45, 0, 1]);

trackTiltDeg.value = '52';
trackTiltDeg.dispatch('input');
assert.equal(trackTiltDegValue.textContent, '52°');
assert.deepEqual(perspectiveCalls.at(-1), [true, 52, 0, 1]);

laneCoverPercent.value = '30';
laneCoverPercent.dispatch('input');
assert.equal(laneCoverPercentValue.textContent, '30%');
assert.deepEqual(perspectiveCalls.at(-1), [true, 52, 30, 1]);

sceneScale.value = '1.15';
sceneScale.dispatch('change');
assert.equal(sceneScaleValue.textContent, '1.15');
assert.deepEqual(perspectiveCalls.at(-1), [true, 52, 30, 1.15]);

// Unchecking tiltTrack disables only the angle slider; cover and scale stay editable.
tiltTrack.checked = false;
tiltTrack.dispatch('change');
assert.equal(trackTiltDeg.disabled, true);
assert.equal(Boolean(laneCoverPercent.disabled), false);
assert.equal(Boolean(sceneScale.disabled), false);
assert.deepEqual(perspectiveCalls.at(-1), [false, 52, 30, 1.15]);

laneCoverPercent.value = '20';
laneCoverPercent.dispatch('change');
assert.deepEqual(perspectiveCalls.at(-1), [false, 52, 20, 1.15]);
sceneScale.value = '0.85';
sceneScale.dispatch('input');
assert.deepEqual(perspectiveCalls.at(-1), [false, 52, 20, 0.85]);

const apiResult = perspectiveView.setPerspective(true, 35, 40, 1.1);
assert.deepEqual(apiResult, { enabled: true, tiltDeg: 35, laneCoverPercent: 40, sceneScale: 1.1 });
assert.equal(tiltTrack.checked, true);
assert.equal(trackTiltDeg.disabled, false);
assert.equal(trackTiltDeg.value, '35');
assert.equal(trackTiltDegValue.textContent, '35°');
assert.equal(laneCoverPercent.value, '40');
assert.equal(laneCoverPercentValue.textContent, '40%');
assert.equal(sceneScale.value, '1.10');
assert.equal(sceneScaleValue.textContent, '1.10');
assert.deepEqual(perspectiveCalls.at(-1), [true, 35, 40, 1.1]);

console.log('viewer visual settings view tests passed');
