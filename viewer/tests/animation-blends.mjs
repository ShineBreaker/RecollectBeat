// One externally imported READY frame. Backgrounds are drawn first so mode 9
// follows 70 in the same display list. Its last column must retain subtraction.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { Cdp, ROOT, requireBuild, sleep, startChrome, startServer } from './browser-driver.mjs';

const modes = [0, 1, 2, 3, 5, 6, 8, 13, 75, 70, 9];
const background = [0.25, 0.5, 0.75, 1];
const foreground = [0.8, 0.4, 0.2, 0.5];

function testPackage() {
  const shapes = {};
  const tags = [];
  for (const [index, color] of [background, foreground].entries()) {
    const id = index + 1;
    tags.push({ kind: 'shape', tag_id: 132, index, shape_id: id, reference: 'patch' + id });
    shapes[id] = {
      bounds: [0, 48, 0, 64], vertex_points: [[0, 0], [48, 0], [48, 64], [0, 64]],
      render_params: [{
        mode: 4, flags: 9, tex_index: 0, tex2_index: 0, tri_count: 6,
        indices: [0, 1, 2, 0, 2, 3], rgba: 'ffffffff', blend_color: color,
      }],
    };
  }
  for (const id of [1, 2]) {
    for (const [column, mode] of modes.entries()) {
      const index = tags.length;
      tags.push({
        kind: 'place_object', tag_id: 127, index, object_id: index, depth: index,
        source_tag_id: id, update: false, projection: 'affine', matrix_parts: { translate: true },
        transform: { a: 1, b: 0, c: 0, d: 1, tx: 16 + column * 64, ty: 40, tz: 0 },
        mult_color: [1, 1, 1, 1], add_color: [0, 0, 0, 0], blend: id === 1 ? 0 : mode,
        color_present: false, has_transform: true, has_color: false, has_blend: true,
        has_rotation_origin: false, unhandled_flags: 0,
      });
    }
  }
  return { ir_version: 1, archive: 'gmparts', scenes: [{
    name: 'ready', exported_name: 'ready', fps: 60, rect: [0, 720, 0, 80], width: 720, height: 80,
    frames: [{ start: 0, count: tags.length }], tags, shapes,
  }] };
}

requireBuild();
const dir = await fs.mkdtemp(path.join(os.tmpdir(), 'rb-blends-'));
let server, browser, cdp;
try {
  await fs.writeFile(path.join(dir, 'gmparts.anim.json'), JSON.stringify(testPackage()));
  const collection = testPackage().scenes[0];
  Object.assign(collection, { name: 'eff_justcollection', exported_name: 'eff_justcollection',
    width: 48, height: 64, rect: [0, 48, 0, 64] });
  collection.shapes[1].render_params[0].blend_color = [1, 0, 1, 1];
  collection.tags = [collection.tags[0], { ...collection.tags[2], index: 1,
    transform: { a: 1, b: 0, c: 0, d: 1, tx: 24, ty: 32, tz: 0 } }];
  collection.frames = [{ start: 0, count: 2 }];
  await fs.writeFile(path.join(dir, 'gmobject.anim.json'),
    JSON.stringify({ ir_version: 1, archive: 'gmobject', scenes: [collection] }));
  await fs.copyFile(path.join(ROOT, 'tests/fixtures/synthetic.json'), path.join(dir, 'sample.json'));
  process.env.RB_ANIM_DIR = dir;
  server = await startServer(dir, '', dir);
  browser = await startChrome(path.join(dir, 'browser'));
  cdp = new Cdp(browser.wsUrl);
  await cdp.open();
  const { targetId } = await cdp.send('Target.createTarget', { url: 'about:blank' });
  const { sessionId } = await cdp.send('Target.attachToTarget', { targetId, flatten: true });
  const send = (method, params = {}) => cdp.send(method, params, sessionId);
  async function evaluate(expression) {
    const reply = await send('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true });
    if (reply.exceptionDetails) throw new Error(reply.exceptionDetails.exception?.description ?? reply.exceptionDetails.text);
    return reply.result.value;
  }
  await send('Page.enable');
  await send('Page.navigate', { url: 'http://127.0.0.1:' + server.port + '/?chart=sample.json&paused=1' });
  for (let attempt = 0; attempt < 300; attempt++) {
    if (await evaluate('window.__rbViewer?.loaded()?.loaded')) break;
    await sleep(100);
  }
  assert.equal(await evaluate('window.__rbViewer.skin().animationScenes'), 2);
  await evaluate('window.__rbViewer.setTime(-151/60)');
  const clip = await evaluate(`(() => {
    const { x, y, width, height } = document.querySelector('#canvas').getBoundingClientRect();
    return { x, y, width, height, scale: 1 };
  })()`);
  async function samplePixels(points) {
    await evaluate('new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)))');
    const { data } = await send('Page.captureScreenshot', { format: 'png', clip });
    return evaluate(`(async () => {
      const img = await createImageBitmap(await (await fetch('data:image/png;base64,' + ${JSON.stringify(data)})).blob());
      const ctx = new OffscreenCanvas(img.width, img.height).getContext('2d');
      ctx.drawImage(img, 0, 0);
      const scale = Math.min(img.width / 768, img.height / 1360);
      return ${JSON.stringify(points)}.map(([x, y]) => Array.from(ctx.getImageData(
        Math.round(img.width / 2 + (x - 384) * scale),
        Math.round(img.height / 2 + (y - 680) * scale), 1, 1
      ).data).slice(0, 3));
    })()`);
  }
  const pixels = await samplePixels(modes.map((_, i) => [40 + 64 * i, 680]));
  // Direct 8-bit RGB output of the D3D9 blend equations (K112).
  const expected = [
    [134, 115, 121], [134, 115, 121], [134, 115, 121], [57, 89, 115],
    [204, 128, 191], [64, 102, 51], [166, 179, 217], [102, 102, 76],
    [166, 128, 166], [0, 77, 165], [0, 77, 165],
  ];
  for (const [i, pixel] of pixels.entries()) {
    assert.ok(pixel.every((v, ch) => Math.abs(v - expected[i][ch]) <= 1),
      'AFP mode ' + modes[i] + ' drew ' + pixel + ' (expected ' + expected[i] + ')');
  }
  console.log('AFP blend pixels', pixels);

  // Both outer bands pulse with the chart beat. Sample the centre separately
  // so a regression that dims the entire judgement line also fails (K120).
  const empty = JSON.parse(await fs.readFile(path.join(dir, 'sample.json'), 'utf8'));
  Object.assign(empty, { notes: [], sopoints: [], bpmchanges: [],
    numnotes: 0, numgeneratednotes: 0, numsopoints: 0, numbpmchanges: 0 });
  await evaluate(`window.__rbViewer.loadChartText(${JSON.stringify(JSON.stringify(empty))}, 'beat')`);
  await evaluate("window.__rbViewer.setOptions('0x6b04d9dc', 0, true, 'game')");
  const points = [204, 1098].flatMap(y => [-34, 0, 34].map(dy => [245, y + dy]));
  const frames = [];
  for (const step of [0, 14, 28, 31, 14]) {
    const state = await evaluate(`window.__rbViewer.setTime(${step}/60)`);
    assert.equal(state.frame, step);
    frames.push(await samplePixels(points));
  }
  for (const [i, channel] of [2, 0].entries()) {
    const sample = (frame, layer) => frame[3 * i + layer][channel];
    for (const band of [0, 2]) {
      const [beat, middle, trough, following] = frames.map(frame => sample(frame, band));
      assert.ok(beat > middle && middle > trough && following > middle,
        `half ${i} band ${band} did not pulse: ${[beat, middle, trough, following]}`);
    }
    const centres = frames.map(frame => sample(frame, 1));
    assert.ok(Math.max(...centres) - Math.min(...centres) <= 2,
      `half ${i} centre changed with beat: ${centres}`);
  }
  assert.deepEqual(frames[4], frames[1], 'both judgement lines should replay the same beat');

  // The native multiply is f64 even though the beat envelope is f32 (K107).
  // At step 23, 23/70 is 0.32857143: the envelope times 70 stays just below
  // 47, while an f32 multiply rounds to 47 and brightens the band by 1%.
  // Both charts are sampled at the same step so the background and HUD are
  // identical; only the glow percentage differs.
  async function boundaryGlow(event) {
    const chart = {
      ...empty,
      startbpm: 120,
      numbpmchanges: 1,
      bpmchanges: [{ type: 3, id: 0, time: 17, event }],
    };
    await evaluate(`window.__rbViewer.loadChartText(${JSON.stringify(JSON.stringify(chart))}, 'boundary')`);
    const state = await evaluate(`window.__rbViewer.setTime(${24}/60)`);
    assert.equal(state.frame, 24);
    assert.ok(Math.abs(state.bpm - event) < 1e-9, `boundary BPM ${state.bpm}`);
    return samplePixels(points);
  }
  const trunc76 = await boundaryGlow(3600 / 70);
  const trunc77 = await boundaryGlow(3600 / 71.875);
  assert.deepEqual([trunc76[1], trunc76[4]], [trunc77[1], trunc77[4]],
    'the centre stripe must not follow the band percentage');
  const boundaryBands = [0, 2, 3, 5];
  assert.ok(boundaryBands.every((i) => trunc76[i].every((v, ch) => v <= trunc77[i][ch])),
    'the f64 truncation boundary must remain one percent darker');
  assert.ok(boundaryBands.some((i) => trunc76[i].some((v, ch) => v < trunc77[i][ch])),
    'the one-percent boundary must reach the rendered pixels');

  // The entire 12 px foreground stays opaque across the width, including its
  // coloured shoulders. Translucent pixels here would expose the pulsing band.
  const shoulders = [204, 1098].flatMap(y =>
    [6, 384, 762].flatMap(x => [[x, y - 3], [x, y + 3]]));
  async function linePixels(step, positions) {
    await evaluate(`window.__rbViewer.setTime(${step}/60)`);
    return samplePixels(positions);
  }
  assert.deepEqual(await linePixels(0, shoulders), await linePixels(28, shoulders),
    'the centre stripe should be steady from left edge to right edge');

  // K143: the native shader saturates the layer before sampling the texture.
  const slowdown = { ...empty, startbpm: 180, numbpmchanges: 1,
    bpmchanges: [{ type: 3, id: 0, time: -1000, event: 90 }] };
  await evaluate(`window.__rbViewer.loadChartText(${JSON.stringify(JSON.stringify(slowdown))}, 'slowdown')`);
  const full = await linePixels(1, points);
  for (const step of [2, 17]) {
    assert.deepEqual(await linePixels(step, points), full, 'over-range layer retains the 100% pixels');
  }
  assert.notDeepEqual(await linePixels(73, points), full, 'bands dim when the layer drops below 100%');

  // The field consumes one due tempo record per step (K141). A second one at
  // step 64 leaves the clock on 225 BPM, including past a later 90 BPM event.
  const changes = [
    { type: 3, id: 0, time: 1067, event: 225 },
    { type: 3, id: 1, time: 1070, event: 450 },
    { type: 3, id: 2, time: 1334, event: 90 },
  ];
  async function sampleTempo(count) {
    const chart = { ...empty, startbpm: 112.5, numbpmchanges: count, bpmchanges: changes.slice(0, count) };
    await evaluate(`window.__rbViewer.loadChartText(${JSON.stringify(JSON.stringify(chart))}, 'tempo')`);
    const samples = [];
    for (const step of [65, 73, 81, 91, 73]) {
      const state = await evaluate(`window.__rbViewer.setTime(${step}/60)`);
      assert.equal(state.bpm, 225, `field BPM at step ${step}`);
      samples.push(await samplePixels(points));
    }
    return samples;
  }
  const reference = await sampleTempo(1);
  assert.notDeepEqual(reference[0], reference[2], 'both sides sampled across a beat');
  assert.deepEqual(reference[1], reference[4], 'tempo-change seek restores the same pixels');
  assert.deepEqual(await sampleTempo(3), reference, 'coincident changes preserve the field beat');

  // A 79 -> 128 BPM jump retimes both outer bands while the 12 px centre
  // stripe stays at full strength. The field consumes the record at step 64;
  // the displayed glow uses the preceding update, so the two clock readings
  // coincide on the next step and then advance at the new period.
  const tempoJump = { ...empty, startbpm: 79, numbpmchanges: 1,
    bpmchanges: [{ type: 3, id: 0, time: 1067, event: 128 }] };
  await evaluate(`window.__rbViewer.loadChartText(${JSON.stringify(JSON.stringify(tempoJump))}, 'tempo-jump')`);
  const jump = [];
  for (const step of [63, 64, 65, 66, 67, 79, 93]) {
    const state = await evaluate(`window.__rbViewer.setTime(${step}/60)`);
    assert.equal(state.frame, step);
    const pixels = await samplePixels(points);
    jump.push({ step, bpm: state.bpm, pixels });
  }
  assert.equal(jump[0].bpm, 79, 'step 63 still runs the old tempo');
  assert.equal(jump[1].bpm, 128, 'step 64 consumes the new tempo');
  const bandValue = (frame, half, band) => frame.pixels[half * 3 + band][half === 0 ? 2 : 0];
  for (const [half, label] of [[0, 'red'], [1, 'blue']]) {
    for (const band of [0, 2]) {
      assert.ok(bandValue(jump[2], half, band) > bandValue(jump[1], half, band),
        `${label} band ${band} did not brighten on the coincident reading`);
      assert.ok(bandValue(jump[3], half, band) < bandValue(jump[2], half, band),
        `${label} band ${band} did not follow the new period`);
    }
  }
  const brightest = jump.reduce((best, frame) => bandValue(frame, 0, 0) > bandValue(best, 0, 0) ? frame : best);
  const dimmest = jump.reduce((best, frame) => bandValue(frame, 0, 0) < bandValue(best, 0, 0) ? frame : best);
  assert.notEqual(brightest.step, dimmest.step, 'the sampled beat must span a real glow range');
  for (const [half, channel] of [[0, 2], [1, 0]]) {
    for (const band of [0, 2]) {
      const index = half * 3 + band;
      assert.ok(brightest.pixels[index][channel] > dimmest.pixels[index][channel],
        `half ${half} band ${band} did not follow the 79->128 BPM glow: ` +
        `${brightest.pixels[index]} vs ${dimmest.pixels[index]}`);
    }
    const centre = half * 3 + 1;
    for (const frame of jump) {
      assert.deepEqual(frame.pixels[centre], jump[0].pixels[centre],
        `half ${half} centre stripe changed at step ${frame.step}`);
    }
  }

  // Play a chart through to the result, then replay it through the same viewer.
  // An uncollected tap gains the external marker at the position of its moving head.
  const source = JSON.parse(await fs.readFile(path.join(dir, 'sample.json'), 'utf8'));
  const tap = { ...source.notes[0], flytime: 1500, reflectnotes: [], numreflectnotes: 0 };
  const practice = JSON.stringify({ ...empty, length: 1800, numnotes: 1, numgeneratednotes: 1, notes: [tap] });
  await evaluate(`window.__rbViewer.loadChartText(${JSON.stringify(practice)}, 'collection')`);
  await evaluate("document.querySelector('#justCollection').click()");
  const head = frame => evaluate(`(() => {
    window.__rbViewer.setTime(${frame} / 60);
    return window.__rbViewer.debug().scene.notes.find(n => n.index === 0);
  })()`);
  const before = await head(60);
  assert.equal(before.collection_head, undefined);
  const position = [[before.x, before.y]];
  const unmarked = await samplePixels(position);
  await evaluate(`(() => {
    const view = window.__rbViewer;
    view.setSpeed(8);
    view.play();
    let now = performance.now();
    for (let i = 0; i < 80 && view.transport().playing; i++) view.tick(now += 50);
    return view.transport().playing;
  })()`).then(playing => assert.equal(playing, false, 'manual play reaches the result'));
  let marked;
  for (let i = 0; i < 100; i++) {
    marked = await head(60);
    if (marked.collection_head === 60) break;
    await sleep(20);
  }
  assert.equal(marked.collection_head, 60);
  assert.deepEqual(await samplePixels(position), [[255, 0, 255]]);
  assert.notDeepEqual(unmarked, [[255, 0, 255]]);
  await evaluate("document.querySelector('#justCollection').click()");
  assert.deepEqual(await samplePixels(position), unmarked);
  // Reload the same chart without either static atlas. Exercise the normal
  // loader, the saved record, and the playfield fallback together.
  await send('Network.enable');
  await send('Network.setCacheDisabled', { cacheDisabled: true });
  await send('Network.setBlockedURLs', { urls: ['*/ui/atlas.*', '*/skin/atlas.*'] });
  await send('Page.navigate', { url: 'about:blank' });
  await send('Page.navigate', { url: 'http://127.0.0.1:' + server.port + '/?chart=sample.json&paused=1' });
  for (let attempt = 0; attempt < 300; attempt++) {
    if (await evaluate('window.__rbViewer?.loaded()?.loaded')) break;
    await sleep(100);
  }
  assert.deepEqual(await evaluate('window.__rbViewer.skin()'), { sprites: 0, animationScenes: 2 });
  await evaluate(`window.__rbViewer.loadChartText(${JSON.stringify(practice)}, 'collection')`);
  await evaluate("window.__rbViewer.setOptions('0x6b04d9dc', 0, true, 'game')");
  await evaluate("document.querySelector('#justCollection').click()");
  for (let i = 0; i < 100; i++) {
    if ((await head(60)).collection_head === 60) break;
    await sleep(20);
  }
  assert.deepEqual(await samplePixels(position), [[255, 0, 255]]);
  // Hit that same tap through the canvas. Slow the transport while CDP is
  // delivering the pointer, then run the ordinary completion/record path.
  const target = await head(89);
  const scale = Math.min(clip.width / 768, clip.height / 1360);
  const click = {
    x: clip.x + clip.width / 2 + (target.x - 384) * scale,
    y: clip.y + clip.height / 2 + (1098 - 680) * scale,
    button: 'left', clickCount: 1,
  };
  await evaluate('window.__rbViewer.setSpeed(0.01); window.__rbViewer.play()');
  await send('Input.dispatchMouseEvent', { ...click, type: 'mousePressed', buttons: 1 });
  await send('Input.dispatchMouseEvent', { ...click, type: 'mouseReleased', buttons: 0 });
  const events = await evaluate(`(() => {
    const view = window.__rbViewer;
    view.setSpeed(8);
    let now = performance.now();
    for (let i = 0; i < 80 && view.transport().playing; i++) view.tick(now += 50);
    return view.events().events;
  })()`);
  assert.ok(events.some(([, player, index, kind, grade]) =>
    player === 0 && index === 0 && kind === 'hit' && grade === 0), 'manual JUST');
  for (let i = 0; i < 100; i++) {
    if ((await head(60)).collection_head == null) break;
    await sleep(20);
  }
  assert.equal((await head(60)).collection_head, undefined);
  assert.notDeepEqual(await samplePixels(position), [[255, 0, 255]]);
  await evaluate(`window.__rbViewer.loadChartText(${JSON.stringify(JSON.stringify(empty))}, 'beat')`);
  const rims = [204, 1098].flatMap(y => [[6, y - 34], [762, y + 34]]);
  for (const side of [0, 1]) {
    await evaluate(`window.__rbViewer.setOptions('0x6b04d9dc', ${side}, true, 'game')`);
    const peak = await linePixels(0, rims);
    const trough = await linePixels(28, rims);
    for (const [i, pixel] of peak.entries()) {
      const channel = (i < 2) === (side === 0) ? 2 : 0;
      assert.ok(pixel[channel] - trough[i][channel] > 30, 'outer rim pulses up to the field edge');
      assert.ok(pixel[channel] > pixel[2 - channel], 'rim follows selected play colour');
    }
    assert.deepEqual(await linePixels(0, shoulders), await linePixels(28, shoulders));
  }
} finally {
  cdp?.close();
  for (const child of [browser?.child, server?.child]) {
    if (child && child.exitCode == null && child.signalCode == null) {
      const exited = new Promise(resolve => child.once('exit', resolve));
      child.kill('SIGTERM');
      await exited;
    }
  }
  await fs.rm(dir, { recursive: true, force: true, maxRetries: 5, retryDelay: 100 });
}
