// DOM adapter for renderer-only visual settings.
//
// The viewer bridge owns renderer methods. This module owns control normalization and the
// mutually-exclusive multi-FX buttons so the page does not duplicate visual option rules.

const clamp = (value, lo, hi) => Math.min(hi, Math.max(lo, value));

export function objectScaleFromSteps(value) {
  const steps = clamp(Number(value) || 0, -3, 1);
  return { steps, scale: 1 + steps * 0.1 };
}

export class VisualSettingsView {
  constructor({ controls, getViewer, documentRef = globalThis.document }) {
    this.controls = controls;
    this.getViewer = getViewer;
    this.document = documentRef;
  }

  bind() {
    this.controls.objectSize.addEventListener('input', () => this.applyObjectSize());
    const { backgroundStyle } = this.controls;
    const applyBackground = () => this.getViewer()?.setBackgroundStyle(Number(backgroundStyle.value));
    backgroundStyle.addEventListener('change', applyBackground);
    applyBackground();
    const { frameStyle } = this.controls;
    const applyFrame = () => this.getViewer()?.setFrameStyle(Number(frameStyle.value));
    frameStyle.addEventListener('change', applyFrame);
    applyFrame();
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
  }

  applyObjectSize() {
    const { steps, scale } = objectScaleFromSteps(this.controls.objectSize.value);
    this.controls.objectSizeValue.textContent = String(steps);
    this.getViewer()?.setObjectScale(scale);
    return steps;
  }

  applyMultiFx(button) {
    for (const other of this.document.querySelectorAll('.cseg-btn[data-fx]')) {
      other.classList.toggle('on', other === button);
    }
    this.getViewer()?.setMultiFxClassic(button.dataset.fx === 'classic');
  }
}
