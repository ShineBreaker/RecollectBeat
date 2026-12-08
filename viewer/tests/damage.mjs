// The stage MISS pool contains a 240x240 opaque black quad. The cabinet
// draws the whole movie with AFP blend 8 (D + S*A), so that quad contributes
// no RGB, and the field scissor keeps it between the two cabinet borders.
// This test renders the same movie three times: a transparent quad as the
// baseline, a magenta quad to prove the layer is live, and the authored black
// quad to prove it adds no RGB. It also checks that the magenta probe cannot
// leak below the lower border.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { Cdp, ROOT, requireBuild, sleep, startChrome, startServer } from './browser-driver.mjs';

const COLOR = { clear: '00000000', magenta: 'ff00ffff', black: '000000ff' };

function damagePackage(rgba) {
  return {
    ir_version: 1,
    archive: 'gmexp_effect',
    scenes: [{
      name: 'exp_damage',
      exported_name: 'exp_damage',
      fps: 60,
      rect: [0, 240, 0, 240],
      width: 240,
      height: 240,
      // The authored exp_damage timeline is 30 frames. Keep the same length
      // here so the impact pool's age window matches the real movie.
      frames: Array.from({ length: 30 }, () => ({ start: 0, count: 2 })),
      tags: [
        { kind: 'shape', tag_id: 132, index: 0, shape_id: 8, reference: 'damage' },
        {
          kind: 'place_object', tag_id: 127, index: 1, object_id: 1, depth: 1,
          update: false, source_tag_id: 8, projection: 'none',
          transform: { a: 1, d: 1, b: 0, c: 0, tx: 0, ty: 0, tz: 0 },
          mult_color: [1, 1, 1, 1], add_color: [0, 0, 0, 0],
          color_present: false, has_transform: true, has_color: false,
          has_blend: false, has_rotation_origin: false, unhandled_flags: 0,
        },
      ],
      shapes: {
        8: {
          bounds: [0, 240, 0, 240],
          vertex_points: [[0, 0], [240, 0], [240, 240], [0, 240]],
          render_params: [{
            mode: 4, flags: 9, tex_index: 0, tex2_index: 0, tri_count: 6,
            indices: [0, 1, 2, 0, 2, 3], rgba,
            blend_color: rgba === COLOR.magenta
              ? [1, 0, 1, 1]
              : rgba === COLOR.black ? [0, 0, 0, 1] : [0, 0, 0, 0],
          }],
        },
      },
    }],
  };
}

async function prepare(rgba) {
  const dir = await fs.mkdtemp(path.join(os.tmpdir(), 'rb-damage-'));
  const anim = path.join(dir, 'anim');
  await fs.mkdir(anim);
  await fs.writeFile(path.join(anim, 'gmexp_effect.anim.json'), JSON.stringify(damagePackage(rgba)));
  await fs.copyFile(path.join(ROOT, 'tests/fixtures/synthetic.json'), path.join(dir, 'synthetic.json'));
  process.env.RB_ANIM_DIR = anim;
  return dir;
}

async function main() {
  const profile = await fs.mkdtemp(path.join(os.tmpdir(), 'rb-damage-chrome-'));
  const browser = await startChrome(profile);
  const cdp = new Cdp(browser.wsUrl);
  try {
    await cdp.open();
    const { targetId } = await cdp.send('Target.createTarget', { url: 'about:blank' });
    const { sessionId } = await cdp.send('Target.attachToTarget', { targetId, flatten: true });
    const send = (method, params = {}) => cdp.send(method, params, sessionId);
    async function evaluate(expression) {
      const reply = await send('Runtime.evaluate', {
        expression, returnByValue: true, awaitPromise: true,
      });
      if (reply.exceptionDetails) {
        throw new Error(reply.exceptionDetails.exception?.description ?? reply.exceptionDetails.text);
      }
      return reply.result.value;
    }
    await send('Page.enable');

    async function capture(rgba) {
      const dir = await prepare(rgba);
      const server = await startServer(dir, '', dir);
      try {
        await send('Page.navigate', {
          url: 'http://127.0.0.1:' + server.port + '/?chart=synthetic.json&paused=1',
        });
        let loaded = false;
        for (let attempt = 0; attempt < 600; attempt++) {
          loaded = await evaluate('Boolean(window.__rbViewer?.loaded()?.loaded)');
          if (loaded) break;
          await sleep(100);
        }
        assert.equal(loaded, true, 'the viewer did not load');
        const skin = await evaluate('window.__rbViewer.skin()');
        assert.equal(skin.animationScenes, 1, 'the damage movie must reach the GPU');
        await evaluate("window.__rbViewer.setOptions('0x6b04d9dc', 0, true, 'game')");
        const clip = await evaluate(`(() => {
          const { x, y, width, height } = document.querySelector('#canvas').getBoundingClientRect();
          return { x, y, width, height, scale: 1 };
        })()`);
        await evaluate('window.__rbViewer.setTime(0.6)');
        await evaluate('new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)))');
        const { data } = await send('Page.captureScreenshot', { format: 'png', clip });
        return data;
      } finally {
        server.child.kill('SIGTERM');
      }
    }

    async function diff(before, after) {
      return evaluate(`(async () => {
        const load = async (base64) => {
          const image = await createImageBitmap(
            await (await fetch('data:image/png;base64,' + base64)).blob());
          const canvas = new OffscreenCanvas(image.width, image.height);
          const context = canvas.getContext('2d');
          context.drawImage(image, 0, 0);
          return {
            width: image.width,
            height: image.height,
            data: context.getImageData(0, 0, image.width, image.height).data,
          };
        };
        const [a, b] = await Promise.all([load(${JSON.stringify(before)}),
          load(${JSON.stringify(after)})]);
        const scale = Math.min(a.width / 768, a.height / 1360);
        const offsetX = (a.width - 768 * scale) / 2;
        const offsetY = (a.height - 1360 * scale) / 2;
        let changed = 0;
        let outside = 0;
        let max = 0;
        for (let y = 0; y < a.height; y++) {
          for (let x = 0; x < a.width; x++) {
            const i = (y * a.width + x) * 4;
            const delta = Math.max(
              Math.abs(a.data[i] - b.data[i]),
              Math.abs(a.data[i + 1] - b.data[i + 1]),
              Math.abs(a.data[i + 2] - b.data[i + 2]),
            );
            if (delta === 0) continue;
            const logicalX = (x - offsetX) / scale;
            const logicalY = (y - offsetY) / scale;
            if (logicalY > 1226) outside += 1;
            if (logicalX >= 0 && logicalX <= 768 && logicalY >= 80 && logicalY <= 1222) {
              changed += 1;
              max = Math.max(max, delta);
            }
          }
        }
        return { changed, outside, max };
      })()`);
    }

    const clear = await capture(COLOR.clear);
    const magenta = await capture(COLOR.magenta);
    const black = await capture(COLOR.black);
    const magentaDiff = await diff(magenta, clear);
    const blackDiff = await diff(black, clear);
    assert.ok(magentaDiff.changed > 0,
      `the magenta damage probe never reached the screen: ${JSON.stringify(magentaDiff)}`);
    assert.ok(magentaDiff.max >= 20,
      `the magenta damage probe was too dim: ${JSON.stringify(magentaDiff)}`);
    assert.equal(magentaDiff.outside, 0,
      `the damage movie escaped below the cabinet border: ${JSON.stringify(magentaDiff)}`);
    assert.equal(blackDiff.changed, 0,
      `the additive black quad changed rendered RGB: ${JSON.stringify(blackDiff)}`);
    console.log('damage pixels', { magenta: magentaDiff, black: blackDiff });
  } finally {
    cdp.close();
    browser.child.kill('SIGTERM');
  }
}

requireBuild();
await main();
