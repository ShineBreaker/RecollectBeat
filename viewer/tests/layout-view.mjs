import assert from 'node:assert/strict';
import { LayoutView } from '../www/layout-view.mjs';

function control() {
  return {
    classList: {
      values: new Set(),
      toggle(name, enabled) {
        if (enabled) this.values.add(name);
        else this.values.delete(name);
      },
    },
    setAttribute(name, value) {
      this[name] = value;
    },
    addEventListener() {},
    textContent: '',
    offsetHeight: 42,
  };
}

const controls = {
  settingsToggle: control(),
  settingsClose: control(),
  settingsOverlay: control(),
  libraryToggle: control(),
  libraryClose: control(),
  libraryTab: control(),
  transportClose: control(),
  transportTab: control(),
  transport: control(),
};
const documentRef = {
  body: control(),
  documentElement: {
    style: {
      values: new Map(),
      setProperty(name, value) {
        this.values.set(name, value);
      },
    },
  },
};
const view = new LayoutView({ controls, documentRef });

view.setSettingsOpen(true);
assert.equal(view.isSettingsOpen(), true);
assert.equal(controls.settingsOverlay.classList.values.has('hidden'), false);
assert.equal(controls.settingsToggle['aria-expanded'], 'true');
view.setSettingsOpen(false);
assert.equal(controls.settingsOverlay.classList.values.has('hidden'), true);

view.setLibraryCollapsed(true);
assert.equal(documentRef.body.classList.values.has('library-collapsed'), true);
assert.equal(controls.libraryToggle.textContent, '›');
view.toggleLibrary();
assert.equal(documentRef.body.classList.values.has('library-collapsed'), false);
assert.equal(controls.libraryToggle.textContent, '‹');

view.setTransportCollapsed(false);
assert.equal(documentRef.documentElement.style.values.get('--tp-push'), '42px');
view.setTransportCollapsed(true);
assert.equal(documentRef.documentElement.style.values.get('--tp-push'), '0px');

console.log('viewer layout view tests passed');
