// DOM adapter for renderer-only visual settings.
//
// The viewer bridge owns renderer methods. This module owns control normalization and the
// mutually-exclusive multi-FX buttons so the page does not duplicate visual option rules.

import { t } from './i18n.mjs';

const clamp = (value, lo, hi) => Math.min(hi, Math.max(lo, value));

const escapeHtml = (value) => String(value)
  .replace(/&/g, '&amp;')
  .replace(/</g, '&lt;')
  .replace(/>/g, '&gt;')
  .replace(/"/g, '&quot;');

const STYLE_COUNTS = { gmbg: 3, gmframe: 6 };

function presentStyles(archives, prefix) {
  const present = new Set();
  for (const name of archives ?? []) {
    const match = new RegExp(`^${prefix}_(\\d+)$`).exec(String(name));
    if (match && Number(match[1]) < STYLE_COUNTS[prefix]) present.add(Number(match[1]));
  }
  return [...present].sort((a, b) => a - b);
}

function fillStyleSelect(select, hint, present, plainLabel, hintText) {
  const options = [
    { value: -1, label: plainLabel },
    ...present.map((index) => ({ value: index, label: t('settings.style_number', { n: index + 1 }) })),
  ];
  const keep = options.some((option) => option.value === Number(select.value))
    ? select.value : '-1';
  select.innerHTML = options
    .map((option) => `<option value="${option.value}">${escapeHtml(option.label)}</option>`)
    .join('');
  select.value = keep;
  if (hint) {
    hint.textContent = present.length ? '' : hintText;
    hint.hidden = present.length > 0;
  }
}

/** Web viewer keeps the original 5-step profile: step 0 is the 72 px canvas (1.0), 10% per step. */
export function objectScaleFromSteps(value) {
  const steps = clamp(Number(value) || 0, -3, 1);
  return { steps, scale: 1 + steps * 0.1 };
}

export const PERSPECTIVE_DEFAULTS = Object.freeze({
  enabled: false,
  tiltDeg: 45,
  laneCoverPercent: 0,
  sceneScale: 1,
});

function finiteOr(value, fallback) {
  const number = Number(value);
  return Number.isFinite(number) ? number : fallback;
}

/** Clamp track tilt, lane cover and scene scale to the ranges shared with PlayfieldPerspective. */
export function normalizePerspective({
  enabled = PERSPECTIVE_DEFAULTS.enabled,
  tiltDeg = PERSPECTIVE_DEFAULTS.tiltDeg,
  laneCoverPercent = PERSPECTIVE_DEFAULTS.laneCoverPercent,
  sceneScale = PERSPECTIVE_DEFAULTS.sceneScale,
} = {}) {
  return {
    enabled: Boolean(enabled),
    tiltDeg: clamp(finiteOr(tiltDeg, PERSPECTIVE_DEFAULTS.tiltDeg), 0, 60),
    laneCoverPercent: clamp(finiteOr(laneCoverPercent, PERSPECTIVE_DEFAULTS.laneCoverPercent), 0, 70),
    sceneScale: clamp(finiteOr(sceneScale, PERSPECTIVE_DEFAULTS.sceneScale), 0.5, 1.25),
  };
}

function hasPerspectiveControls(controls) {
  return Boolean(controls.tiltTrack && controls.trackTiltDeg
    && controls.laneCoverPercent && controls.sceneScale);
}

export class VisualSettingsView {
  constructor({ controls, getViewer, documentRef = globalThis.document }) {
    this.controls = controls;
    this.getViewer = getViewer;
    this.document = documentRef;
  }

  bind() {
    this.controls.objectSize.addEventListener('input', () => this.applyObjectSize());
    this.applyObjectSize();
    const { backgroundStyle } = this.controls;
    const applyBackground = () => this.getViewer()?.setBackgroundStyle(Number(backgroundStyle.value));
    backgroundStyle.addEventListener('change', applyBackground);
    applyBackground();
    const { frameStyle } = this.controls;
    const applyFrame = () => this.getViewer()?.setFrameStyle(Number(frameStyle.value));
    frameStyle.addEventListener('change', applyFrame);
    applyFrame();
    const judgeAreaOverlay = this.controls.judgeAreaOverlay;
    const applyJudgeOverlay = () => {
      this.getViewer()?.setJudgeAreaOverlay(judgeAreaOverlay?.checked ?? false);
    };
    judgeAreaOverlay?.addEventListener('change', applyJudgeOverlay);
    applyJudgeOverlay();
    const { hitStyleLower, hitStyleUpper } = this.controls;
    const applyHits = () => this.getViewer()?.setHitStyles(
      hitStyleLower.value === '1', hitStyleUpper.value === '1',
    );
    for (const select of [hitStyleLower, hitStyleUpper]) {
      select.addEventListener('change', applyHits);
    }
    applyHits();
    for (const button of this.document.querySelectorAll('.cseg-btn[data-fx]')) {
      button.addEventListener('click', () => this.applyMultiFx(button));
    }
    this.bindPerspective();
  }

  // Stage movies are imported skin animations (gmbg_*/gmframe_*), not bundled:
  // offer only the styles present on this page, plus the plain default — the same
  // rule the hit-sound set picker follows. Call after every skin load or clear.
  syncAnimStyles(archives) {
    const { backgroundStyle, frameStyle, backgroundStyleHint, frameStyleHint } = this.controls;
    fillStyleSelect(
      backgroundStyle, backgroundStyleHint, presentStyles(archives, 'gmbg'),
      t('settings.background_default'), t('settings.background_hint'),
    );
    fillStyleSelect(
      frameStyle, frameStyleHint, presentStyles(archives, 'gmframe'),
      t('settings.frame_none'), t('settings.frame_hint'),
    );
    this.getViewer()?.setBackgroundStyle(Number(backgroundStyle.value));
    this.getViewer()?.setFrameStyle(Number(frameStyle.value));
  }

  applyObjectSize() {
    const { steps, scale } = objectScaleFromSteps(this.controls.objectSize.value);
    this.controls.objectSizeValue.textContent = String(steps);
    this.getViewer()?.setObjectScale(scale);
    return steps;
  }

  bindPerspective() {
    if (!hasPerspectiveControls(this.controls)) return;
    const { tiltTrack, trackTiltDeg, laneCoverPercent, sceneScale } = this.controls;
    for (const element of [tiltTrack, trackTiltDeg, laneCoverPercent, sceneScale]) {
      element.addEventListener('input', () => this.applyPerspective());
      element.addEventListener('change', () => this.applyPerspective());
    }
    this.applyPerspective();
  }

  applyPerspective() {
    if (!hasPerspectiveControls(this.controls)) return null;
    const {
      tiltTrack, trackTiltDeg, trackTiltDegValue,
      laneCoverPercent, laneCoverPercentValue,
      sceneScale, sceneScaleValue,
    } = this.controls;
    const values = normalizePerspective({
      enabled: tiltTrack.checked,
      tiltDeg: trackTiltDeg.value,
      laneCoverPercent: laneCoverPercent.value,
      sceneScale: sceneScale.value,
    });
    trackTiltDeg.disabled = !values.enabled;
    trackTiltDeg.value = String(values.tiltDeg);
    laneCoverPercent.value = String(values.laneCoverPercent);
    sceneScale.value = values.sceneScale.toFixed(2);
    if (trackTiltDegValue) trackTiltDegValue.textContent = `${values.tiltDeg}°`;
    if (laneCoverPercentValue) laneCoverPercentValue.textContent = `${values.laneCoverPercent}%`;
    if (sceneScaleValue) sceneScaleValue.textContent = values.sceneScale.toFixed(2);
    this.getViewer()?.setPerspective?.(
      values.enabled, values.tiltDeg, values.laneCoverPercent, values.sceneScale,
    );
    return values;
  }

  setPerspective(enabled, tiltDeg, laneCoverPercent, sceneScale) {
    const values = normalizePerspective({ enabled, tiltDeg, laneCoverPercent, sceneScale });
    if (!hasPerspectiveControls(this.controls)) {
      this.getViewer()?.setPerspective?.(
        values.enabled, values.tiltDeg, values.laneCoverPercent, values.sceneScale,
      );
      return values;
    }
    const { tiltTrack, trackTiltDeg, laneCoverPercent: cover, sceneScale: scale } = this.controls;
    tiltTrack.checked = values.enabled;
    trackTiltDeg.value = String(values.tiltDeg);
    cover.value = String(values.laneCoverPercent);
    scale.value = values.sceneScale.toFixed(2);
    return this.applyPerspective();
  }

  applyMultiFx(button) {
    for (const other of this.document.querySelectorAll('.cseg-btn[data-fx]')) {
      other.classList.toggle('on', other === button);
    }
    this.getViewer()?.setMultiFxClassic(button.dataset.fx === 'classic');
  }
}
