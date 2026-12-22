import assert from 'node:assert/strict';
import { OptionsView } from '../www/options-view.mjs';

function control(value = '') {
  return {
    value,
    checked: false,
    disabled: false,
    addEventListener(type, listener) {
      this.listeners ??= {};
      this.listeners[type] = listener;
    },
    dispatch(type, event = {}) {
      this.listeners?.[type]?.(event);
    },
    blur() {
      this.blurred = true;
    },
  };
}

const controls = {
  mode: control('auto'),
  playerSide: control('0'),
  showOpponent: control(),
  hiSpeed: control('1'),
  gauge: control('standard'),
  seed: control('0x1'),
  reroll: control(),
  useSkin: control(),
};
const changes = [];
const skinChanges = [];
const view = new OptionsView({
  controls,
  onOptionsChange: (payload) => changes.push(payload),
  onSkinChange: (enabled) => skinChanges.push(enabled),
  cryptoRef: {
    getRandomValues(values) {
      values[0] = 0x1234;
      return values;
    },
  },
});

view.bind();
assert.deepEqual(view.read(), {
  seed: 1,
  side: 0,
  opponent: false,
  mode: 'auto',
  hiSpeed: 1,
  gauge: 'standard',
});

view.setValues({ seed: '7', side: 1, opponent: true, mode: 'game', hiSpeed: 2, gauge: 'hard' });
assert.deepEqual(view.read(), {
  seed: 7,
  side: 1,
  opponent: true,
  mode: 'game',
  hiSpeed: 2,
  gauge: 'hard',
});
view.applySnapshot({
 seed_hex: '',
  player_side: 0,
  show_opponent: false,
  mode: 'preview',
  hi_speed: 1.5,
  gauge: 'hard',
});
assert.equal(view.mode(), 'preview');
assert.equal(controls.hiSpeed.value, '1.5');
assert.equal(controls.gauge.value, 'hard');

view.toggleOpponent();
assert.equal(controls.showOpponent.checked, true);
view.cycleHiSpeed(1);
assert.equal(controls.hiSpeed.value, '1.6');
view.cycleHiSpeed(-1);
assert.equal(controls.hiSpeed.value, '1.5');
view.setOpponentDisabled(true);
assert.equal(controls.showOpponent.disabled, true);
view.reflectSkinAvailability(true);
assert.equal(controls.useSkin.disabled, false);
assert.equal(controls.useSkin.checked, true);
view.reflectSkinAvailability(false);
assert.equal(controls.useSkin.disabled, true);
assert.equal(controls.useSkin.checked, false);
// restore the checked state the change-dispatch assertion below relies on
view.reflectSkinAvailability(true);

controls.mode.dispatch('change');
controls.useSkin.dispatch('change');
controls.seed.dispatch('keydown', { key: 'Enter', preventDefault() {} });
controls.reroll.dispatch('click');
assert.deepEqual(changes, [undefined, undefined, undefined]);
assert.deepEqual(skinChanges, [true]);
assert.equal(controls.seed.value, '0x00001234');
assert.equal(controls.seed.blurred, true);

console.log('viewer options view tests passed');

const fallControl = control('arcade');
let fallChanges = 0;
const fallView = new OptionsView({
  controls: { ...controls, fallMode: fallControl },
  onOptionsChange: () => assert.fail('fall mode must not rebuild playback options'),
  onFallModeChange: () => fallChanges++,
  onSkinChange() {},
  cryptoRef: { getRandomValues: (values) => values },
});
fallView.bind();
assert.equal(fallView.read().fallMode, 'arcade');
fallControl.value = 'vertical';
fallControl.dispatch('change');
assert.equal(fallChanges, 1);
