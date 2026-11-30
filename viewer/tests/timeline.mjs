import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { binAtTime, densityFromChart, timeAtX, xAtTime } from '../www/timeline.mjs';

function density() {
  const result = densityFromChart(
    {
      notes: [
        { starttime: 0, flytime: 0 },
        { starttime: 500, flytime: 250 },
        { starttime: 1000, flytime: 0 },
        { starttime: 2000, flytime: 0 },
      ],
    },
    -0.1,
    2,
    4,
  );
  assert.deepEqual(result, {
    bins: 4,
    first_time: -0.1,
    end_time: 2,
    counts: [1, 1, 1, 0],
  });
}

function mapping() {
  const near = (actual, expected) => assert.ok(Math.abs(actual - expected) < 1e-12);
  assert.equal(timeAtX(0, 100, -0.1, 2), -0.1);
  near(timeAtX(50, 100, -0.1, 2), 0.95);
  assert.equal(timeAtX(-1, 0, -0.1, 2), -0.1);
  assert.equal(timeAtX(101, 100, -0.1, 2), 2);
  assert.equal(xAtTime(-0.1, 100, -0.1, 2), 0);
  near(xAtTime(0.95, 100, -0.1, 2), 50);
  assert.equal(xAtTime(2, 100, -0.1, 2), 100);
  assert.equal(binAtTime(-0.1, -0.1, 2, 4), 0);
  assert.equal(binAtTime(2, -0.1, 2, 4), 4);
}

function architectureBoundary() {
  const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
  const main = fs.readFileSync(path.join(root, 'www', 'main.js'), 'utf8');
  for (const helper of ['function densityFromChart', 'function timeAtX', 'function xAtTime']) {
    assert.equal(main.includes(helper), false, `main.js must not own ${helper}`);
  }
  assert.equal(main.includes("from './timeline.mjs'"), true);
}

density();
mapping();
architectureBoundary();
console.log('timeline tests passed');
