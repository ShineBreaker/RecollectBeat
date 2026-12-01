import assert from 'node:assert/strict';
import { LibraryView, normalizeFilters } from '../www/library-view.mjs';

assert.deepEqual(normalizeFilters(), { query: '', version: '', diff: '', sort: 'title' });
assert.deepEqual(normalizeFilters({ query: 42, version: null, diff: 't4', sort: 'level' }), {
  query: '42',
  version: '',
  diff: 't4',
  sort: 'level',
});

function control(value = '') {
  return {
    value,
    addEventListener(type, listener) {
      this.listeners ??= {};
      this.listeners[type] = listener;
    },
  };
}

const controls = {
  search: control(),
  version: control(),
  diff: control(),
  sort: control('title'),
  reset: control(),
};
const songs = [
  { id: 'a', title: 'Alpha', charts: { h: {} } },
  { id: 'b', title: 'Beta', charts: { w: {} } },
];
const catalog = {
  songs,
  filtered(filters) {
    return filters.query ? songs.filter((song) => song.title.includes(filters.query)) : songs;
  },
  findSong(id) {
    return songs.find((song) => song.id === id) ?? null;
  },
};
const list = { addEventListener() {} };
const view = new LibraryView({
  catalog,
  cardView: null,
  list,
  empty: null,
  count: null,
  controls,
  getBrowse: () => null,
  getSelection: () => null,
  onSelect: () => {},
  onDecide: () => {},
  requestFrame: () => {},
});

view.setFilters({ query: 'Alpha' });
assert.equal(view.filteredCount(), 1);
assert.equal(controls.search.value, 'Alpha');
view.resetFilters();
assert.equal(view.filteredCount(), 2);
assert.equal(controls.search.value, '');

console.log('viewer library view tests passed');
