import assert from 'node:assert/strict';
import { keyboardShortcut } from '../www/keyboard.mjs';

const event = (overrides = {}) => ({
  key: '',
  code: '',
  shiftKey: false,
  target: { tagName: 'BODY' },
  ...overrides,
});

assert.deepEqual(keyboardShortcut(event({ code: 'Space' })), {
  type: 'toggle-play',
  preventDefault: true,
});
assert.deepEqual(keyboardShortcut(event({ key: 'ArrowLeft', shiftKey: true })), {
  type: 'seek',
  delta: -1 / 60,
  preventDefault: true,
});
assert.deepEqual(keyboardShortcut(event({ key: 'H', shiftKey: true })), {
  type: 'cycle-hi-speed',
  direction: -1,
  preventDefault: false,
});
assert.deepEqual(keyboardShortcut(event({ key: '3' })), {
  type: 'select-difficulty',
  diff: 'h',
  preventDefault: false,
});
assert.equal(keyboardShortcut(event({ key: 'Enter' }), { hasBrowse: false }), null);
assert.deepEqual(keyboardShortcut(event({ key: 'Enter' }), { hasBrowse: true }), {
  type: 'decide',
  preventDefault: true,
});
assert.equal(keyboardShortcut(event({ key: 'l', target: { tagName: 'INPUT' } })), null);
assert.deepEqual(keyboardShortcut(event({ key: 'Escape', target: { tagName: 'INPUT' } })), {
  type: 'close-settings',
  preventDefault: false,
});

console.log('viewer keyboard tests passed');
