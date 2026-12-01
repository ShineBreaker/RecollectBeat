import assert from 'node:assert/strict';
import {
  availableDiffs,
  cycleBrowseDiff,
  LibraryCatalog,
  audioUrl,
  chartApiUrl,
  coverUrl,
  preferredDiff,
  resolveDiff,
  sfxUrl,
} from '../www/library.mjs';

function response(value, ok = true) {
  return { ok, json: async () => value };
}

async function arcadeCatalog() {
  const calls = [];
  const catalog = new LibraryCatalog(async (url, options) => {
    calls.push([url, options]);
    if (url === '/api/library') {
      return response({
        data_version: 'test',
        fumens_root: '/tmp/fumens',
        songs: [
          {
            id: 'z',
            title: 'Zeta',
            artist: 'b',
            version: 2,
            version_name: 'v2',
            dir: 'Zeta/01',
            cover: 'Zeta/01/cover.png',
            audio: 'Zeta/01/audio.ogg',
            charts: {
              h: { path: 'Zeta/01/notes_hard.json', level: 10, type4: true },
            },
          },
          {
            id: 'a',
            title: 'Alpha',
            artist: 'a',
            version: 1,
            version_name: 'v1',
            dir: 'Alpha',
            charts: { b: { path: 'Alpha/notes_basic.json', level: 2 } },
          },
        ],
        sfx: { sets: { default1: { just: 'hit.ogg' } } },
      });
    }
    throw new Error(`unexpected request ${url}`);
  });

  const loaded = await catalog.load();
  assert.equal(loaded.source, 'arcade');
  assert.equal(catalog.chartCount(), 2);
  assert.equal(catalog.jacketCount(), 1);
  assert.equal(catalog.audioCount(), 1);
  assert.equal(catalog.type4ChartCount(), 1);
  assert.equal(catalog.sfxManifest.sets.default1.just, 'hit.ogg');
  assert.equal(catalog.findSong('A').title, 'Alpha');
  assert.equal(catalog.findSongByPath('Zeta/01/notes_hard.json').diff, 'h');
  assert.equal(catalog.filtered({ query: '', version: '', diff: 't4', sort: 'title' }).length, 1);
  assert.equal(catalog.filtered({ query: '', version: '', diff: '', sort: 'title' })[0].id, 'a');
  assert.equal(calls.length, 1);
  assert.equal(calls[0][1].cache, 'no-store');
}

async function fileFallback() {
  const calls = [];
  const catalog = new LibraryCatalog(async (url) => {
    calls.push(url);
    if (url === '/api/library') return response({ songs: [] });
    if (url === '/api/charts') {
      return response({
        charts: ['folder/one.json', { path: 'folder/two.json' }, { bad: true }],
        charts_root: '/tmp/charts',
      });
    }
    throw new Error(`unexpected request ${url}`);
  });
  const loaded = await catalog.load();
  assert.equal(loaded.source, 'files');
  assert.deepEqual(catalog.songs.map((song) => song.id), ['folder/one.json', 'folder/two.json']);
  assert.equal(catalog.data, null, 'file-list fallback keeps the legacy library root contract');
  assert.deepEqual(calls, ['/api/library', '/api/charts']);
}

async function bpmCache() {
  let requests = 0;
  const catalog = new LibraryCatalog(async (url) => {
    requests += 1;
    assert.equal(url, chartApiUrl('folder/chart.json'));
    return response({ startbpm: 142.5 });
  });
  const [first, second] = await Promise.all([
    catalog.chartBpm('folder/chart.json'),
    catalog.chartBpm('folder/chart.json'),
  ]);
  assert.equal(first, 142.5);
  assert.equal(second, 142.5);
  assert.equal(requests, 1);
}

async function chartText() {
  const catalog = new LibraryCatalog(async (url, options) => {
    assert.equal(url, chartApiUrl('folder/chart.json'));
    assert.equal(options.cache, 'no-store');
    return {
      ok: true,
      status: 200,
      text: async () => '{"header":1}',
    };
  });
  assert.equal(await catalog.chartText('folder/chart.json'), '{"header":1}');
}

async function mediaResources() {
  const calls = [];
  const catalog = new LibraryCatalog(async (url, options) => {
    calls.push([url, options]);
    return {
      ok: true,
      status: 200,
      arrayBuffer: async () => new Uint8Array([1, 2, 3]).buffer,
    };
  });
  const song = { dir: 'folder/song', audio: 'folder/song/audio.ogg' };
  const audio = await catalog.audioData(song);
  const sfx = await catalog.sfxData('hit.ogg');
  assert.equal(audio.url, '/library/audio/folder%2Fsong.ogg');
  assert.deepEqual([...new Uint8Array(audio.data)], [1, 2, 3]);
  assert.deepEqual([...new Uint8Array(sfx)], [1, 2, 3]);
  assert.deepEqual(calls, [
    ['/library/audio/folder%2Fsong.ogg', { cache: 'force-cache' }],
    ['/library/sfx/hit.ogg', { cache: 'force-cache' }],
  ]);
}

await arcadeCatalog();
await fileFallback();
await bpmCache();
await chartText();
await mediaResources();
assert.equal(coverUrl({ dir: 'A/B', cover: 'A/B/cover.png' }), '/library/cover/A%2FB');
assert.equal(audioUrl({ dir: 'A/B', audio: 'A/B/audio.ogg' }), '/library/audio/A%2FB.ogg');
assert.equal(sfxUrl('sys_shot_default1_just.ogg'), '/library/sfx/sys_shot_default1_just.ogg');

const diffSong = {
  id: 'song',
  charts: {
    h: { level: 10 },
    w: { level: 12 },
  },
};
assert.deepEqual(availableDiffs(diffSong), ['h', 'w']);
assert.deepEqual(availableDiffs({ charts: { x: { level: null } } }), ['x']);
assert.equal(preferredDiff(diffSong), 'h');
assert.equal(preferredDiff({ charts: {} }), null);

assert.equal(resolveDiff(diffSong, 'w'), 'w');
assert.equal(resolveDiff(diffSong, 'm'), 'h');
assert.equal(resolveDiff(diffSong, null), 'h');
assert.equal(resolveDiff({ charts: {} }, 'h'), null);

assert.equal(cycleBrowseDiff(diffSong, null, null), 'h');
assert.equal(cycleBrowseDiff(diffSong, { id: 'song', diff: 'h' }, null), 'w');
assert.equal(cycleBrowseDiff(diffSong, { id: 'song', diff: 'w' }, null), 'h');
assert.equal(cycleBrowseDiff(diffSong, { id: 'other', diff: 'w' }, { id: 'song', diff: 'w' }), 'w');
assert.equal(cycleBrowseDiff(diffSong, { id: 'other', diff: 'w' }, { id: 'song', diff: 'm' }), 'h');
assert.equal(cycleBrowseDiff({ id: 'e', charts: {} }, null, null), null);

console.log('library catalog tests passed');
