import assert from 'node:assert/strict';
import { t } from '../www/i18n.mjs';
import { classifyEntries, importFromFiles, isUnsafePath, parseZip, skinRelativePath, sfxRelativePath } from '../www/importer.mjs';

const text = (value) => new Blob([value]);

// --- path safety and tail rules (same contract as the Android importer) ---
assert.equal(isUnsafePath('/song.json'), true);
assert.equal(isUnsafePath('a\\b.json'), true);
assert.equal(isUnsafePath('a/../b.json'), true);
assert.equal(isUnsafePath('Pkg/song.json'), false);
assert.equal(skinRelativePath('atlas.png'), 'atlas.png');
assert.equal(skinRelativePath('skin/ui/main_base.png'), 'ui/main_base.png');
assert.equal(skinRelativePath('anim/music.anim.json'), 'anim/music.anim.json');
assert.equal(skinRelativePath('anim/textures/music/a.png'), 'anim/textures/music/a.png');
assert.equal(skinRelativePath('random/readme.txt'), null);
assert.equal(sfxRelativePath('pack/hit/default1/just.ogg'), 'hit/default1/just.ogg');
assert.equal(sfxRelativePath('ui/click.ogg'), 'ui/click.ogg');
assert.equal(sfxRelativePath('../hit/evil.ogg'), null);

// --- package classification over loose folder entries ---
const manifest = JSON.stringify({
  id: 'test-song',
  title: 'Test',
  charts: { h: 'notes_hard.json' },
  audio: 'audio.ogg',
  cover: 'cover.png',
});
const classified = await classifyEntries([
  { path: 'My Pack/song.json', blob: text(manifest) },
  { path: 'My Pack/notes_hard.json', blob: text('{"notes":[]}') },
  { path: 'My Pack/audio.ogg', blob: text('audio-bytes') },
  { path: 'My Pack/cover.png', blob: text('cover-bytes') },
  { path: 'My Pack/nested/deep.json', blob: text('ignored') },
  { path: '../evil/song.json', blob: text(manifest) },
  { path: 'skinspot/atlas.png', blob: text('atlas') },
  { path: 'pack/hit/default1/just.ogg', blob: text('hit') },
]);
assert.equal(classified.packages.length, 1);
assert.equal(classified.packages[0].manifest.id, 'test-song');
assert.equal(classified.packages[0].manifest.audio, 'audio.ogg');
assert.equal(classified.packages[0].files.has('notes_hard.json'), true);
assert.equal(classified.packages[0].files.has('deep.json'), false);
assert.equal(classified.skin.get('atlas.png') !== undefined, true);
assert.equal(classified.sfx.get('hit/default1/just.ogg') !== undefined, true);
assert.equal(classified.errors.some((e) => t(e.i18nKey, e.i18nParams).includes('evil')), true);
assert.equal(classified.errors.some((e) => e.i18nKey === 'import_error.unsafe_path' && e.i18nParams.path === '../evil/song.json'), true);

// --- broken package: referenced chart missing ---
const broken = await classifyEntries([
  { path: 'Broken/song.json', blob: text(manifest) },
]);
assert.equal(broken.packages.length, 0);
assert.equal(broken.errors.length > 0, true);
assert.equal(broken.errors[0].i18nKey, 'import_error.chart_missing');
assert.equal(broken.errors[0].i18nParams.label, 'Broken');

// --- ZIP reading: stored entries always; deflate when the runtime supports it ---
function makeZip(entries) {
  const encoder = new TextEncoder();
  const locals = [];
  const centrals = [];
  let offset = 0;
  for (const entry of entries) {
    const nameBytes = encoder.encode(entry.name);
    const compressed = entry.data;
    const local = new DataView(new ArrayBuffer(30));
    local.setUint32(0, 0x04034b50, true);
    local.setUint16(8, entry.method, true);
    local.setUint32(18, compressed.length, true);
    local.setUint32(22, entry.raw.length, true);
    local.setUint16(26, nameBytes.length, true);
    locals.push(new Uint8Array(local.buffer), nameBytes, compressed);
    const central = new DataView(new ArrayBuffer(46));
    central.setUint32(0, 0x02014b50, true);
    central.setUint16(10, entry.method, true);
    central.setUint32(20, compressed.length, true);
    central.setUint32(24, entry.raw.length, true);
    central.setUint16(28, nameBytes.length, true);
    central.setUint32(42, offset, true);
    centrals.push(new Uint8Array(central.buffer), nameBytes);
    offset += 30 + nameBytes.length + compressed.length;
  }
  const cdSize = centrals.reduce((sum, part) => sum + part.length, 0);
  const end = new DataView(new ArrayBuffer(22));
  end.setUint32(0, 0x06054b50, true);
  end.setUint16(10, entries.length, true);
  end.setUint32(12, cdSize, true);
  end.setUint32(16, offset, true);
  return new Blob([...locals, ...centrals, new Uint8Array(end.buffer)]);
}

async function deflate(bytes) {
  const stream = new Blob([bytes]).stream().pipeThrough(new CompressionStream('deflate-raw'));
  const reader = stream.getReader();
  const chunks = [];
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    chunks.push(value);
  }
  return new Uint8Array(await new Blob(chunks).arrayBuffer());
}

const encoder = new TextEncoder();
const storedPayload = encoder.encode(manifest);
const zipEntries = [{ name: 'Stored Pack/song.json', raw: storedPayload, data: storedPayload, method: 0 }];
if (typeof CompressionStream !== 'undefined') {
  const chartBytes = encoder.encode('{"notes":[]}');
  zipEntries.push({
    name: 'Stored Pack/notes_hard.json',
    raw: chartBytes,
    data: await deflate(chartBytes),
    method: 8,
  });
}
const zipBlob = makeZip(zipEntries);
const parsed = await parseZip(zipBlob);
assert.deepEqual(parsed.map((entry) => entry.path).sort(), zipEntries.map((entry) => entry.name).sort());
for (const entry of parsed) {
  const expected = zipEntries.find((candidate) => candidate.name === entry.path);
  assert.equal(await entry.blob.text(), new TextDecoder().decode(expected.raw));
}

const fromZip = await importFromFiles([new File([await zipBlob.arrayBuffer()], 'pack.zip', { type: 'application/zip' })]);
// Without the deflated chart entry the package is reported broken rather than half-imported.
if (typeof CompressionStream === 'undefined') {
  assert.equal(fromZip.packages.length, 0);
} else {
  assert.equal(fromZip.packages.length, 1);
  assert.equal(fromZip.packages[0].manifest.id, 'test-song');
}

await assert.rejects(() => parseZip(new Blob(['not a zip'])), (error) => {
  assert.equal(error.i18nKey, 'import_error.not_zip');
  assert.deepEqual(error.i18nParams, {});
  return true;
});
const badZip = await importFromFiles([new File(['not a zip'], 'bad.zip', { type: 'application/zip' })]);
assert.equal(badZip.errors.length, 1);
assert.equal(badZip.errors[0].i18nKey, 'import_error.zip_file');
assert.equal(badZip.errors[0].i18nParams.file, 'bad.zip');
assert.equal(badZip.errors[0].i18nParams.reason.i18nKey, 'import_error.not_zip');

// The same Android profile supports a self-contained export and a configuration-only ZIP.
for (const includeAssets of [true, false]) {
  const profile = { slots: { 'note.tap': 'demo#blue' }, params: { 'note.tap': { scale: 1.2 } },
    layouts: { gameplay: 'builtin#snapshot-123' }, layout_snapshots: { gameplay: { profiles: { 'gameplay.landscape': { widgets: [] } } } } };
  const files = [['preset.json', { schema_version: 1, name: 'Test', profile }]];
  if (includeAssets) files.push(['skins/demo/skin.json', { schema_version: 2, id: 'demo' }]);
  const zip = makeZip(files.map(([name, value]) => {
    const raw = encoder.encode(JSON.stringify(value));
    return { name, raw, data: raw, method: 0 };
  }));
  const imported = await importFromFiles([new File([zip], 'test.rbpreset.zip')]);
  assert.equal(imported.skinPacks.length, includeAssets ? 2 : 1);
  if (includeAssets) assert.equal(imported.embeddedIds.get(imported.skinPacks[1]), 'demo');
  const { describePack } = await import('../www/skin-packs.mjs');
  const virtual = await describePack(imported.skinPacks[0]);
  const preset = virtual.source.manifest.presets[0];
  assert.deepEqual(preset.slots, profile.slots);
  assert.deepEqual(preset.params, profile.params);
  assert.equal(preset.layouts.gameplay, '@self#layouts/gameplay.json');
  assert.deepEqual(JSON.parse(await virtual.files.get('layouts/gameplay.json').text()), profile.layout_snapshots.gameplay);
}
console.log('viewer importer tests passed');
