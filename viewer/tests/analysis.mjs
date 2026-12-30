import assert from 'node:assert/strict';
import { reader, retain, timelineTotals, TIMELINE_TYPES, TIMELINE_COLORS } from '../www/analysis.mjs';

const report = (achievementBasisPoints, extra = {}) => ({
  achievementBasisPoints,
  playerIndex: 0,
  autoplay: false,
  ...extra,
});

assert.deepEqual(retain([], report(9000, { autoplay: true })), []);
assert.deepEqual(retain([], report(9000, { playerIndex: 1 })), []);
const olderBest = report(9900, { score: 100 });
const olderScore = report(9800, { score: 9999 });
const trimmed = retain([...Array.from({ length: 200 }, (_, i) => report(8000 - i, { score: i + 1000 })), olderBest, olderScore], report(7000, { score: 1200 }));
assert.equal(trimmed.length, 202);
assert.equal(trimmed.includes(olderBest), true);
assert.equal(trimmed.includes(olderScore), true);
assert.equal(retain([], report(9012))[0].achievementBasisPoints, 9012);
const oldReplay = report(9200, { score: 123, inputs: [{ id: 1, kind: 'down', x: 0.5, y: 0.5, time: 1 }] });
const replayRetention = retain([...Array.from({ length: 20 }, (_, i) => report(8000 - i, { score: i })), oldReplay], report(7000, { score: 999 }));
assert.deepEqual(replayRetention.find(item => item.achievementBasisPoints === 9200).inputs, []);
const infiniteJr = report(9300, { score: 15000, mods: { enabled: ['infinite_just_reflec'] }, scoreMultiplier: 0.85 });
assert.equal(retain([], infiniteJr)[0], infiniteJr);

assert.deepEqual(TIMELINE_TYPES, ['tap', 'long', 'slide', 'slider', 'switchLong']);
assert.equal(new Set(TIMELINE_COLORS).size, 5);
assert.deepEqual(
  timelineTotals({
    timeline: [
      { tap: 2, long: 1, slide: 0, slider: 3, switchLong: 1 },
      { tap: 0, long: 2, slide: 4, slider: 1, switchLong: 0 },
      { tap: 1, long: 0, slide: 0, switchLong: 2 },
    ],
  }),
  { tap: 3, long: 3, slide: 4, slider: 4, switchLong: 3 },
);

let calls = 0;
const catalog = {
  source: 'local',
  data: {},
  songs: [{ id: 'one', charts: { h: { path: 'one.json' } } }],
  async chartText(path) {
    return path;
  },
};
const chartReader = reader(catalog, {
  analyzeChart(text, corpus) {
    calls += 1;
    assert.equal(corpus.length, 0);
    return { chartHash: text, axes: {} };
  },
});
chartReader.refresh();
assert.equal((await chartReader('one.json')).chartHash, 'one.json');
await chartReader('one.json');
assert.equal(calls, 1);
catalog.data = {};
chartReader.refresh();
await chartReader('one.json');
assert.equal(calls, 2);

console.log('analysis history/cache tests passed');
