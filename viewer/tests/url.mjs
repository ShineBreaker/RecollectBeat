import assert from 'node:assert/strict';
import { parseViewerUrl, songUrl } from '../www/url.mjs';

function parse() {
  const route = parseViewerUrl(
    'https://example.test/viewer?mode=preview&side=1&seed=0x12&opponent=0&settings=1&speed=1.5&hispeed=2.5&mods=easy%2Chalf_time&modrate=0.75&q=foo%20bar&version=6&diffFilter=t4&sort=new&chart=a%2Fb.json&t=1.25&playing=1',
  );
  assert.deepEqual(route, {
    mode: 'preview',
    side: '1',
    seed: '0x12',
    opponent: false,
    settings: true,
    speed: '1.5',
    hiSpeed: 2.5,
    gauge: null,
    fall: null,
    mods: 'easy,half_time',
    modrate: '0.75',
    filters: { query: 'foo bar', version: '6', diff: 't4', sort: 'new' },
    filtersChanged: true,
    chart: 'a/b.json',
    song: null,
    diff: null,
    time: 1.25,
    playing: true,
  });
}

function preserveInvalidAndMissingValues() {
  const route = parseViewerUrl('https://example.test/viewer?mode=bad&hispeed=9&t=');
  assert.equal(route.mode, null);
  assert.equal(route.hiSpeed, null);
  assert.equal(route.gauge, null);
  assert.equal(parseViewerUrl('https://example.test/viewer?gauge=hard').gauge, 'hard');
  assert.equal(route.mods, null);
  assert.equal(route.modrate, null);
  assert.equal(parseViewerUrl('https://example.test/viewer?gauge=bogus').gauge, null);
  assert.equal(parseViewerUrl('https://example.test/viewer?fall=vertical').fall, 'vertical');
  assert.equal(parseViewerUrl('https://example.test/viewer?fall=arcade').fall, 'arcade');
  assert.equal(parseViewerUrl('https://example.test/viewer?fall=bogus').fall, null);
  assert.equal(route.fall, null);
  assert.equal(route.time, 0);
  assert.equal(route.side, null);
  assert.equal(route.filtersChanged, false);
  assert.equal(
    parseViewerUrl('https://example.test/viewer?hispeed=1.23').hiSpeed,
    null,
    'off-grid HI-SPEED values are rejected before they reach the core geometry',
  );
}

function updateSongUrl() {
  const url = songUrl('https://example.test/viewer?chart=a.json&q=hello', 'song/a', 'w');
  assert.equal(url.searchParams.get('song'), 'song/a');
  assert.equal(url.searchParams.get('diff'), 'w');
  assert.equal(url.searchParams.get('chart'), null);
  assert.equal(url.searchParams.get('q'), 'hello');
}

parse();
preserveInvalidAndMissingValues();
updateSongUrl();
console.log('viewer URL tests passed');
