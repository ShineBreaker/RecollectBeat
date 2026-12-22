// DOM adapter for viewer playback options.
//
// options.mjs owns the value conversion and public option shape. This module owns form controls,
// keyboard-friendly editing and renderer option toggles, while page callbacks apply side effects.

import { controlsFromSnapshot, readOptions } from './options.mjs';
import { t } from './i18n.mjs';

const HI_SPEEDS = Object.freeze(
  Array.from({ length: 21 }, (_, index) => String(1 + index / 10)),
);

export class OptionsView {
  constructor({ controls, onOptionsChange, onFallModeChange = onOptionsChange, onSkinChange, cryptoRef = globalThis.crypto }) {
    this.controls = controls;
    this.onOptionsChange = onOptionsChange;
    this.onFallModeChange = onFallModeChange;
    this.onSkinChange = onSkinChange;
    this.crypto = cryptoRef;
  }

  bind() {
    this.controls.mode.addEventListener('change', () => {
      this.onOptionsChange();
    });
    for (const control of [
      this.controls.playerSide,
      this.controls.showOpponent,
      this.controls.hiSpeed,
      this.controls.gauge,
      this.controls.fallMode,
    ]) {
      if (!control) continue;
      control.addEventListener('change', () =>
        control === this.controls.fallMode ? this.onFallModeChange() : this.onOptionsChange());
    }
    this.controls.useSkin.addEventListener('change', () => {
      this.onSkinChange(this.controls.useSkin.checked);
    });
    this.controls.seed.addEventListener('change', () => this.onOptionsChange());
    this.controls.seed.addEventListener('keydown', (event) => {
      if (event.key !== 'Enter') return;
      event.preventDefault();
      this.onOptionsChange();
      this.controls.seed.blur();
    });
    this.controls.reroll.addEventListener('click', () => {
      const [seed] = this.crypto.getRandomValues(new Uint32Array(1));
      this.controls.seed.value = '0x' + seed.toString(16).padStart(8, '0');
      this.onOptionsChange();
    });
  }

  read() {
    const fields = {
      seed: this.controls.seed.value,
      side: this.controls.playerSide.value,
      opponent: this.controls.showOpponent.checked,
      mode: this.controls.mode.value,
      hiSpeed: this.controls.hiSpeed.value,
      gauge: this.controls.gauge.value,
    };
    if (this.controls.fallMode) fields.fallMode = this.controls.fallMode.value;
    return readOptions(fields);
  }

  applySnapshot(snapshot) {
    this.setValues(controlsFromSnapshot(snapshot));
  }

  setValues(values) {
    if (values.seed != null) this.controls.seed.value = values.seed;
    if (values.side != null) this.controls.playerSide.value = String(values.side);
    if (values.opponent != null) this.controls.showOpponent.checked = Boolean(values.opponent);
    if (values.mode != null) this.controls.mode.value = values.mode;
    if (values.hiSpeed != null) this.controls.hiSpeed.value = String(values.hiSpeed);
    if (values.gauge != null) this.controls.gauge.value = values.gauge;
    if (values.fallMode != null && this.controls.fallMode) this.controls.fallMode.value = values.fallMode;
  }

  gauge() {
    return this.controls.gauge.value;
  }

  mode() {
    return this.controls.mode.value;
  }

  setOpponentDisabled(disabled) {
    this.controls.showOpponent.disabled = Boolean(disabled);
  }

  toggleOpponent() {
    this.controls.showOpponent.checked = !this.controls.showOpponent.checked;
  }

  cycleHiSpeed(direction) {
    const index = HI_SPEEDS.indexOf(this.controls.hiSpeed.value);
    const next = (index + direction + HI_SPEEDS.length) % HI_SPEEDS.length;
    this.controls.hiSpeed.value = HI_SPEEDS[next];
  }

  // The toggle only exists when an exported arcade atlas is present on this machine;
  // without it the builtin svg skin is the only look and there is nothing to switch.
  reflectSkinAvailability(hasArcade) {
    this.controls.useSkin.disabled = !hasArcade;
    this.controls.useSkin.checked = hasArcade;
    this.refreshSkinTooltip(hasArcade);
  }

  refreshSkinTooltip(hasArcade) {
    this.controls.useSkin.title = t(hasArcade ? 'options.skin_tooltip_on' : 'options.skin_tooltip_off');
  }
}
