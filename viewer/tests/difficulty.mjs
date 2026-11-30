import assert from 'node:assert/strict';
import { createDifficultyDigits, difficultyFamily } from '../www/difficulty.mjs';

function fakeDocument() {
  return {
    createElement(tagName) {
      return {
        tagName,
        className: '',
        children: [],
        appendChild(child) {
          this.children.push(child);
        },
      };
    },
  };
}

assert.equal(difficultyFamily('b'), 'b');
assert.equal(difficultyFamily('w'), 'wh');
assert.equal(difficultyFamily('x'), 'wh');

const empty = createDifficultyDigits(fakeDocument(), (name) => `/skin/${name}`, 'h', null);
assert.equal(empty.children.length, 0);

const digits = createDifficultyDigits(fakeDocument(), (name) => `/skin/${name}`, 'w', 12);
assert.equal(digits.className, 'lv-digits');
assert.equal(digits.children[0].tagName, 'img');
assert.equal(digits.children[0].alt, '12');
assert.equal(digits.children[0].src, '/skin/main_difas_wh_11');

console.log('viewer difficulty tests passed');
